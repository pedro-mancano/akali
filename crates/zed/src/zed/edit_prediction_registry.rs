#[cfg(feature = "ai")]
mod full {
use client::{Client, UserStore};
use codestral::{CodestralEditPredictionDelegate, load_codestral_api_key};
use collections::HashMap;
use copilot::CopilotEditPredictionDelegate;
use edit_prediction::{EditPredictionModel, ZedEditPredictionDelegate, fim};
use editor::{EditPredictionRequestTrigger, Editor};
use gpui::{AnyWindowHandle, App, AppContext as _, Context, Entity, WeakEntity};
use language::language_settings::{
    EditPredictionPromptFormat, EditPredictionProvider, all_language_settings,
};

use settings::SettingsStore;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use ui::Window;

pub fn init(client: Arc<Client>, user_store: Entity<UserStore>, cx: &mut App) {
    edit_prediction::EditPredictionStore::global(&client, &user_store, cx);

    let editors: Rc<RefCell<HashMap<WeakEntity<Editor>, AnyWindowHandle>>> = Rc::default();
    cx.observe_new({
        let editors = editors.clone();
        let client = client.clone();
        let user_store = user_store.clone();
        move |editor: &mut Editor, window, cx: &mut Context<Editor>| {
            if !editor.mode().is_full() {
                return;
            }

            let Some(window) = window else {
                return;
            };

            let editor_handle = cx.entity().downgrade();
            cx.on_release({
                let editor_handle = editor_handle.clone();
                let editors = editors.clone();
                move |_, _| {
                    editors.borrow_mut().remove(&editor_handle);
                }
            })
            .detach();

            editors
                .borrow_mut()
                .insert(editor_handle, window.window_handle());
            let provider_config = edit_prediction_provider_config_for_settings(cx);
            assign_edit_prediction_provider(
                editor,
                provider_config,
                EditPredictionRequestTrigger::EditorCreated,
                &client,
                user_store.clone(),
                window,
                cx,
            );
        }
    })
    .detach();

    cx.on_action(clear_edit_prediction_store_edit_history);

    cx.subscribe(&user_store, {
        let editors = editors.clone();
        let client = client.clone();

        move |user_store, event, cx| match event {
            client::user::Event::PrivateUserInfoUpdated
            | client::user::Event::OrganizationChanged => {
                let provider_config = edit_prediction_provider_config_for_settings(cx);
                assign_edit_prediction_providers(
                    &editors,
                    provider_config,
                    EditPredictionRequestTrigger::UserInfoChanged,
                    &client,
                    user_store,
                    cx,
                );
            }
            _ => {}
        }
    })
    .detach();

    cx.observe_global::<SettingsStore>({
        let mut previous_config = edit_prediction_provider_config_for_settings(cx);
        move |cx| {
            let new_provider_config = edit_prediction_provider_config_for_settings(cx);

            if new_provider_config != previous_config {
                telemetry::event!(
                    "Edit Prediction Provider Changed",
                    from = previous_config.map(|config| config.name()),
                    to = new_provider_config.map(|config| config.name())
                );

                previous_config = new_provider_config;
                assign_edit_prediction_providers(
                    &editors,
                    new_provider_config,
                    EditPredictionRequestTrigger::ProviderChanged,
                    &client,
                    user_store.clone(),
                    cx,
                );
            }
        }
    })
    .detach();
}

fn edit_prediction_provider_config_for_settings(cx: &App) -> Option<EditPredictionProviderConfig> {
    let settings = &all_language_settings(None, cx).edit_predictions;
    let provider = settings.provider;
    match provider {
        EditPredictionProvider::None => None,
        EditPredictionProvider::Copilot => Some(EditPredictionProviderConfig::Copilot),
        EditPredictionProvider::Zed => {
            Some(EditPredictionProviderConfig::Zed(EditPredictionModel::Zeta))
        }
        EditPredictionProvider::Codestral => Some(EditPredictionProviderConfig::Codestral),
        EditPredictionProvider::Ollama | EditPredictionProvider::OpenAiCompatibleApi => {
            let custom_settings = if provider == EditPredictionProvider::Ollama {
                settings.ollama.as_ref()?
            } else {
                settings.open_ai_compatible_api.as_ref()?
            };

            let mut format = custom_settings.prompt_format;
            if format == EditPredictionPromptFormat::Infer {
                if let Some(inferred_format) = fim::infer_prompt_format(&custom_settings.model) {
                    format = inferred_format;
                } else {
                    // todo: notify user that prompt format inference failed
                    return None;
                }
            }

            if matches!(format, EditPredictionPromptFormat::Zeta(_)) {
                Some(EditPredictionProviderConfig::Zed(EditPredictionModel::Zeta))
            } else if format == EditPredictionPromptFormat::Sweep {
                Some(EditPredictionProviderConfig::Zed(
                    EditPredictionModel::SweepPrompt,
                ))
            } else {
                Some(EditPredictionProviderConfig::Zed(
                    EditPredictionModel::Fim { format },
                ))
            }
        }

        EditPredictionProvider::Mercury => Some(EditPredictionProviderConfig::Zed(
            EditPredictionModel::Mercury,
        )),
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum EditPredictionProviderConfig {
    Copilot,
    Codestral,
    Zed(EditPredictionModel),
}

impl EditPredictionProviderConfig {
    fn name(&self) -> &'static str {
        match self {
            EditPredictionProviderConfig::Copilot => "Copilot",
            EditPredictionProviderConfig::Codestral => "Codestral",
            EditPredictionProviderConfig::Zed(model) => match model {
                EditPredictionModel::Zeta => "Zeta",
                EditPredictionModel::Fim { .. } => "FIM",
                EditPredictionModel::SweepPrompt => "Sweep Prompt",
                EditPredictionModel::Mercury => "Mercury",
            },
        }
    }
}

fn clear_edit_prediction_store_edit_history(_: &edit_prediction::ClearHistory, cx: &mut App) {
    if let Some(ep_store) = edit_prediction::EditPredictionStore::try_global(cx) {
        ep_store.update(cx, |ep_store, _| ep_store.clear_history());
    }
}

fn assign_edit_prediction_providers(
    editors: &Rc<RefCell<HashMap<WeakEntity<Editor>, AnyWindowHandle>>>,
    provider_config: Option<EditPredictionProviderConfig>,
    trigger: EditPredictionRequestTrigger,
    client: &Arc<Client>,
    user_store: Entity<UserStore>,
    cx: &mut App,
) {
    if provider_config == Some(EditPredictionProviderConfig::Codestral) {
        load_codestral_api_key(cx).detach();
    }
    for (editor, window) in editors.borrow().iter() {
        _ = window.update(cx, |_window, window, cx| {
            _ = editor.update(cx, |editor, cx| {
                assign_edit_prediction_provider(
                    editor,
                    provider_config,
                    trigger,
                    client,
                    user_store.clone(),
                    window,
                    cx,
                );
            })
        });
    }
}

fn assign_edit_prediction_provider(
    editor: &mut Editor,
    provider_config: Option<EditPredictionProviderConfig>,
    trigger: EditPredictionRequestTrigger,
    client: &Arc<Client>,
    user_store: Entity<UserStore>,
    window: &mut Window,
    cx: &mut Context<Editor>,
) {
    // TODO: Do we really want to collect data only for singleton buffers?
    let singleton_buffer = editor.buffer().read(cx).as_singleton();

    match provider_config {
        None => {
            editor.set_edit_prediction_provider::<ZedEditPredictionDelegate>(
                None, trigger, window, cx,
            );
        }
        Some(EditPredictionProviderConfig::Copilot) => {
            let ep_store = edit_prediction::EditPredictionStore::global(client, &user_store, cx);
            let Some(project) = editor.project().cloned() else {
                return;
            };
            let copilot =
                ep_store.update(cx, |this, cx| this.start_copilot_for_project(&project, cx));

            if let Some(copilot) = copilot {
                if let Some(buffer) = singleton_buffer {
                    copilot.update(cx, |copilot, cx| {
                        copilot.register_buffer(&buffer, cx);
                    });
                }
                let provider = cx.new(|_| CopilotEditPredictionDelegate::new(copilot));
                editor.set_edit_prediction_provider(Some(provider), trigger, window, cx);
            }
        }
        Some(EditPredictionProviderConfig::Codestral) => {
            let http_client = client.http_client();
            let provider = cx.new(|_| CodestralEditPredictionDelegate::new(http_client));
            editor.set_edit_prediction_provider(Some(provider), trigger, window, cx);
        }
        Some(EditPredictionProviderConfig::Zed(model)) => {
            let ep_store = edit_prediction::EditPredictionStore::global(client, &user_store, cx);

            if let Some(organization_configuration) =
                user_store.read(cx).current_organization_configuration()
            {
                if !organization_configuration.edit_prediction.is_enabled {
                    editor.set_edit_prediction_provider::<ZedEditPredictionDelegate>(
                        None, trigger, window, cx,
                    );

                    return;
                }
            }

            if let Some(project) = editor.project() {
                ep_store.update(cx, |ep_store, cx| {
                    ep_store.set_edit_prediction_model(model);
                    if let Some(buffer) = &singleton_buffer {
                        ep_store.register_buffer(buffer, project, cx);
                    }
                });

                let provider = cx.new(|cx| {
                    ZedEditPredictionDelegate::new(
                        project.clone(),
                        singleton_buffer,
                        &client,
                        &user_store,
                        cx,
                    )
                });
                editor.set_edit_prediction_provider(Some(provider), trigger, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::MultiBuffer;
    use gpui::{BorrowAppContext, TestAppContext};
    use settings::{EditPredictionPromptFormatContent, EditPredictionProvider, SettingsStore};
    use workspace::AppState;

    #[gpui::test]
    async fn test_sweep_prompt_format_routes_to_sweep_prompt_model(cx: &mut TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            client::init(&app_state.client, cx);
            language_model::init(cx);
            app_state
        });

        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store: &mut SettingsStore, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.project.all_languages.edit_predictions =
                        Some(settings::EditPredictionSettingsContent {
                            provider: Some(EditPredictionProvider::OpenAiCompatibleApi),
                            open_ai_compatible_api: Some(
                                settings::CustomEditPredictionProviderSettingsContent {
                                    api_url: Some(
                                        "http://localhost:8080/v1/completions".to_string(),
                                    ),
                                    model: Some("sweep-next-edit-1.5b".to_string()),
                                    prompt_format: Some(EditPredictionPromptFormatContent::Sweep),
                                    ..Default::default()
                                },
                            ),
                            ..Default::default()
                        });
                });
            });
        });

        let config = cx.update(|cx| edit_prediction_provider_config_for_settings(cx));
        assert!(
            matches!(
                config,
                Some(EditPredictionProviderConfig::Zed(
                    EditPredictionModel::SweepPrompt,
                ))
            ),
            "expected self-hosted sweep prompt format to route to SweepPrompt"
        );

        let provider_name = config.map(|config| config.name());
        assert_eq!(provider_name, Some("Sweep Prompt"));

        drop(app_state);
    }

    #[gpui::test]
    async fn test_ollama_provider_routes_to_fim_model(cx: &mut TestAppContext) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            client::init(&app_state.client, cx);
            language_model::init(cx);
            app_state
        });

        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store: &mut SettingsStore, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.project.all_languages.edit_predictions =
                        Some(settings::EditPredictionSettingsContent {
                            provider: Some(EditPredictionProvider::Ollama),
                            ollama: Some(settings::OllamaEditPredictionSettingsContent {
                                api_url: Some("http://localhost:11434".to_string()),
                                model: Some("qwen2.5-coder:3b".to_string().into()),
                                prompt_format: Some(EditPredictionPromptFormatContent::Infer),
                                ..Default::default()
                            }),
                            ..Default::default()
                        });
                });
            });
        });

        let config = cx.update(|cx| edit_prediction_provider_config_for_settings(cx));
        assert!(
            matches!(
                config,
                Some(EditPredictionProviderConfig::Zed(
                    EditPredictionModel::Fim {
                        format: EditPredictionPromptFormat::Qwen,
                    }
                ))
            ),
            "expected qwen2.5-coder model to infer the Qwen FIM prompt format"
        );

        let provider_name = config.map(|config| config.name());
        assert_eq!(provider_name, Some("FIM"));

        drop(app_state);
    }

    #[gpui::test]
    async fn test_subscribe_uses_stale_provider_config_after_settings_change(
        cx: &mut TestAppContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            client::init(&app_state.client, cx);
            language_model::init(cx);
            client::RefreshLlmTokenListener::register(
                app_state.client.clone(),
                app_state.user_store.clone(),
                cx,
            );
            editor::init(cx);
            app_state
        });

        // Override the default provider to None so the subscribe closure
        // captures None at init time. (The test default is Zed/Zeta1, which
        // is a no-op on project-less editors and would mask the bug.)
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store: &mut SettingsStore, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.project.all_languages.edit_predictions =
                        Some(settings::EditPredictionSettingsContent {
                            provider: Some(EditPredictionProvider::None),
                            ..Default::default()
                        });
                });
            });
        });

        cx.update(|cx| {
            init(app_state.client.clone(), app_state.user_store.clone(), cx);
        });

        // Create an editor in a window so observe_new registers it.
        let editor = cx.add_window(|window, cx| {
            let buffer = cx.new(|_cx| MultiBuffer::new(language::Capability::ReadWrite));
            Editor::new(editor::EditorMode::full(), buffer, None, window, cx)
        });

        editor
            .update(cx, |editor, _window, _cx| {
                assert!(
                    editor.edit_prediction_provider().is_none(),
                    "editor should start with no provider when settings = None"
                );
            })
            .unwrap();

        // Change settings to Codestral. The observe_global closure updates its
        // own copy of provider_config and assigns Codestral to all editors.
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store: &mut SettingsStore, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.project.all_languages.edit_predictions =
                        Some(settings::EditPredictionSettingsContent {
                            provider: Some(EditPredictionProvider::Codestral),
                            ..Default::default()
                        });
                });
            });
        });

        editor
            .update(cx, |editor, _window, _cx| {
                assert!(
                    editor.edit_prediction_provider().is_some(),
                    "editor should have a provider after changing settings to Codestral"
                );
            })
            .unwrap();

        // Emit PrivateUserInfoUpdated. The subscribe closure should use the
        // CURRENT provider config (Codestral), but due to the bug it uses the
        // stale init-time value (None) and clears the provider.
        cx.update(|cx| {
            app_state.user_store.update(cx, |_, cx| {
                cx.emit(client::user::Event::PrivateUserInfoUpdated);
            });
        });
        cx.run_until_parked();

        editor
            .update(cx, |editor, _window, _cx| {
                assert!(
                    editor.edit_prediction_provider().is_some(),
                    "BUG: subscribe closure used stale provider_config (None) instead of current (Codestral)"
                );
            })
            .unwrap();
    }
}
}

#[cfg(feature = "ai")]
pub use full::init;

#[cfg(all(feature = "copilot-inline", not(feature = "ai")))]
mod copilot_only {
    use client::{Client, UserStore};
    use collections::HashMap;
    use copilot::{
        Copilot, CopilotEditPredictionDelegate, GlobalCopilotAuth, Reinstall, Restart, Status,
        request::StatusKind,
    };
    use editor::{EditPredictionRequestTrigger, Editor};
    use fs::Fs;
    use gpui::{
        Action as _, Anchor, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle,
        Focusable as _, Global, IntoElement, Render, Subscription, WeakEntity, Window,
    };
    use language::language_settings::{EditPredictionProvider, all_language_settings};
    use project::{DisableAiSettings, Project};
    use settings::{Settings, SettingsStore, update_settings_file};
    use std::{cell::RefCell, rc::Rc, sync::Arc};
    use ui::{
        ButtonStyle, Color, ContextMenu, ContextMenuEntry, IconButton, IconName, IconSize,
        PopoverMenu, PopoverMenuHandle, TintColor, Tooltip, prelude::*,
    };
    use workspace::{AppState, HideStatusItem, StatusItemView, Workspace, item::ItemHandle};

    #[derive(Default)]
    struct CopilotProjectRegistry {
        projects: HashMap<WeakEntity<Project>, Entity<Copilot>>,
    }

    impl CopilotProjectRegistry {
        fn get(&self, project: &Entity<Project>) -> Option<Entity<Copilot>> {
            self.projects.get(&project.downgrade()).cloned()
        }

        fn insert(
            &mut self,
            project: &Entity<Project>,
            copilot: Entity<Copilot>,
            cx: &mut Context<Self>,
        ) {
            self.projects.insert(project.downgrade(), copilot);
            cx.notify();
        }

        fn clear(&mut self, cx: &mut Context<Self>) {
            if !self.projects.is_empty() {
                self.projects.clear();
                cx.notify();
            }
        }
    }

    #[derive(Clone)]
    struct GlobalCopilotProjectRegistry(Entity<CopilotProjectRegistry>);

    impl Global for GlobalCopilotProjectRegistry {}

    pub fn init(_client: Arc<Client>, _user_store: Entity<UserStore>, cx: &mut App) {
        let editors: Rc<RefCell<HashMap<WeakEntity<Editor>, AnyWindowHandle>>> = Rc::default();
        let registry = cx.new(|_| CopilotProjectRegistry::default());
        cx.set_global(GlobalCopilotProjectRegistry(registry.clone()));

        cx.observe_new({
            let registry = registry.clone();
            move |workspace: &mut Workspace, _window, _cx| {
                let registry_for_reinstall = registry.clone();
                workspace.register_action(move |workspace, _: &Reinstall, window, cx| {
                    let project = workspace.project().clone();
                    if let Some(copilot) = get_or_start_copilot(&registry_for_reinstall, &project, cx)
                    {
                        copilot_ui::reinstall_and_sign_in(copilot, window, cx);
                    }
                });
                let registry_for_restart = registry.clone();
                workspace.register_action(move |workspace, _: &Restart, _window, cx| {
                    let project = workspace.project().clone();
                    if let Some(copilot) = get_or_start_copilot(&registry_for_restart, &project, cx)
                    {
                        copilot.update(cx, |copilot, cx| copilot.restart(cx));
                    }
                });
            }
        })
        .detach();

        cx.observe_new({
            let editors = editors.clone();
            let registry = registry.clone();
            move |editor: &mut Editor, window, cx: &mut Context<Editor>| {
                if !editor.mode().is_full() {
                    return;
                }
                let Some(window) = window else {
                    return;
                };
                let editor_handle = cx.entity().downgrade();
                cx.on_release({
                    let editor_handle = editor_handle.clone();
                    let editors = editors.clone();
                    move |_, _| {
                        editors.borrow_mut().remove(&editor_handle);
                    }
                })
                .detach();

                editors
                    .borrow_mut()
                    .insert(editor_handle, window.window_handle());
                let enabled = is_copilot_enabled(cx);
                assign_copilot_provider(
                    editor,
                    enabled,
                    &registry,
                    EditPredictionRequestTrigger::EditorCreated,
                    window,
                    cx,
                );
            }
        })
        .detach();

        cx.observe_global::<SettingsStore>({
            let mut was_enabled = is_copilot_enabled(cx);
            move |cx| {
                let is_enabled = is_copilot_enabled(cx);
                if is_enabled != was_enabled {
                    was_enabled = is_enabled;
                    for (editor, window) in editors.borrow().iter() {
                        _ = window.update(cx, |_window, window, cx| {
                            _ = editor.update(cx, |editor, cx| {
                                assign_copilot_provider(
                                    editor,
                                    is_enabled,
                                    &registry,
                                    EditPredictionRequestTrigger::ProviderChanged,
                                    window,
                                    cx,
                                );
                            });
                        });
                    }
                    if !is_enabled {
                        registry.update(cx, |registry, cx| registry.clear(cx));
                    }
                }
            }
        })
        .detach();
    }

    fn is_copilot_enabled(cx: &App) -> bool {
        !DisableAiSettings::get(None, cx).disable_ai
            && all_language_settings(None, cx).edit_predictions.provider
                == EditPredictionProvider::Copilot
    }

    fn get_or_start_copilot(
        registry: &Entity<CopilotProjectRegistry>,
        project: &Entity<Project>,
        cx: &mut App,
    ) -> Option<Entity<Copilot>> {
        if DisableAiSettings::get(None, cx).disable_ai {
            return None;
        }
        if let Some(existing) = registry.read(cx).get(project) {
            return Some(existing);
        }
        let project_ref = project.read(cx);
        let node = project_ref.node_runtime().cloned()?;
        let next_id = project_ref.languages().next_language_server_id();
        let fs = project_ref.fs().clone();
        let copilot = cx.new(|cx| Copilot::new(Some(project.clone()), next_id, fs, node, cx));
        registry.update(cx, |registry, cx| {
            registry.insert(project, copilot.clone(), cx);
        });
        Some(copilot)
    }

    fn assign_copilot_provider(
        editor: &mut Editor,
        enabled: bool,
        registry: &Entity<CopilotProjectRegistry>,
        trigger: EditPredictionRequestTrigger,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) {
        if !enabled {
            editor.set_edit_prediction_provider::<CopilotEditPredictionDelegate>(
                None, trigger, window, cx,
            );
            return;
        }
        let Some(project) = editor.project().cloned() else {
            return;
        };
        let singleton_buffer = editor.buffer().read(cx).as_singleton();
        if let Some(copilot) = get_or_start_copilot(registry, &project, cx) {
            if let Some(buffer) = singleton_buffer {
                copilot.update(cx, |copilot, cx| {
                    copilot.register_buffer(&buffer, cx);
                });
            }
            let provider = cx.new(|_| CopilotEditPredictionDelegate::new(copilot));
            editor.set_edit_prediction_provider(Some(provider), trigger, window, cx);
        }
    }

    pub struct CopilotStatusButton {
        fs: Arc<dyn Fs>,
        project: Entity<Project>,
        copilot: Option<Entity<Copilot>>,
        _copilot_subscription: Option<Subscription>,
        editor_focus_handle: Option<FocusHandle>,
        editor_show_predictions: bool,
        _editor_subscription: Option<Subscription>,
        popover_menu_handle: PopoverMenuHandle<ContextMenu>,
        _subscriptions: Vec<Subscription>,
    }

    impl CopilotStatusButton {
        pub fn new(fs: Arc<dyn Fs>, project: Entity<Project>, cx: &mut Context<Self>) -> Self {
            let mut subscriptions = Vec::new();
            subscriptions.push(cx.observe_global::<SettingsStore>(|this, cx| {
                this.sync_copilot_entity(cx);
                cx.notify();
            }));

            if let Some(registry) = cx.try_global::<GlobalCopilotProjectRegistry>().cloned() {
                subscriptions.push(cx.observe(&registry.0, |this, _, cx| {
                    this.sync_copilot_entity(cx);
                    cx.notify();
                }));
            }

            let mut button = Self {
                fs,
                project,
                copilot: None,
                _copilot_subscription: None,
                editor_focus_handle: None,
                editor_show_predictions: true,
                _editor_subscription: None,
                popover_menu_handle: PopoverMenuHandle::default(),
                _subscriptions: subscriptions,
            };
            button.sync_copilot_entity(cx);
            button
        }

        fn update_active_editor(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
            let editor_ref = editor.read(cx);
            self.editor_show_predictions = editor_ref.edit_predictions_enabled();
            self.editor_focus_handle = Some(editor_ref.focus_handle(cx));
            cx.notify();
        }

        fn sync_copilot_entity(&mut self, cx: &mut Context<Self>) {
            let next_copilot = cx
                .try_global::<GlobalCopilotProjectRegistry>()
                .and_then(|registry| registry.0.read(cx).get(&self.project))
                .or_else(|| cx.try_global::<GlobalCopilotAuth>().map(|auth| auth.0.clone()));

            let same_entity = match (&self.copilot, &next_copilot) {
                (Some(current), Some(next)) => current.entity_id() == next.entity_id(),
                (None, None) => true,
                _ => false,
            };
            if !same_entity {
                self._copilot_subscription = next_copilot
                    .as_ref()
                    .map(|copilot| cx.observe(copilot, |_, _, cx| cx.notify()));
                self.copilot = next_copilot;
            }
        }

        fn status_display(&self, cx: &App) -> (IconName, Color, bool, String, String) {
            if !is_copilot_enabled(cx) {
                return (
                    IconName::CopilotDisabled,
                    Color::Muted,
                    false,
                    "Off".to_string(),
                    "GitHub Copilot: Off".to_string(),
                );
            }

            if !all_language_settings(None, cx).show_edit_predictions(None, cx) {
                return (
                    IconName::CopilotDisabled,
                    Color::Muted,
                    false,
                    "Paused".to_string(),
                    "GitHub Copilot: Paused (All Files)".to_string(),
                );
            }

            if self.editor_focus_handle.is_some() && !self.editor_show_predictions {
                return (
                    IconName::CopilotDisabled,
                    Color::Muted,
                    false,
                    "Paused (This Buffer)".to_string(),
                    "GitHub Copilot: Paused for this buffer".to_string(),
                );
            }

            let Some(copilot) = &self.copilot else {
                return (
                    IconName::CopilotInit,
                    Color::Muted,
                    false,
                    "Idle (open a file to start)".to_string(),
                    "GitHub Copilot: Enabled (idle until file opened)".to_string(),
                );
            };

            let copilot_ref = copilot.read(cx);
            let status = copilot_ref.status();
            let server_notification = copilot_ref.server_status_notification().cloned();
            let is_requesting = copilot_ref.is_requesting();

            match status {
                Status::Disabled => (
                    IconName::CopilotDisabled,
                    Color::Muted,
                    false,
                    "Off".to_string(),
                    "GitHub Copilot: Off".to_string(),
                ),
                Status::Starting { .. } => (
                    IconName::CopilotInit,
                    Color::Accent,
                    true,
                    "Booting…".to_string(),
                    "GitHub Copilot: Booting language server…".to_string(),
                ),
                Status::Error(error) => (
                    IconName::CopilotError,
                    Color::Error,
                    false,
                    "Error".to_string(),
                    format!("GitHub Copilot Error: {error}"),
                ),
                Status::SigningIn { .. } => (
                    IconName::CopilotInit,
                    Color::Accent,
                    true,
                    "Signing in…".to_string(),
                    "GitHub Copilot: Waiting for GitHub sign-in…".to_string(),
                ),
                Status::SignedOut { .. } | Status::Unauthorized => (
                    IconName::CopilotInit,
                    Color::Warning,
                    false,
                    "Sign in required".to_string(),
                    "GitHub Copilot: Sign in to GitHub".to_string(),
                ),
                Status::Authorized => {
                    if let Some(notification) = server_notification
                        && matches!(notification.kind, StatusKind::Error | StatusKind::Warning)
                    {
                        let message = notification
                            .message
                            .filter(|msg| !msg.trim().is_empty())
                            .unwrap_or_else(|| "Server warning".to_string());
                        return (
                            IconName::CopilotError,
                            Color::Warning,
                            false,
                            message.clone(),
                            format!("GitHub Copilot: {message}"),
                        );
                    }
                    if is_requesting {
                        (
                            IconName::Copilot,
                            Color::Accent,
                            true,
                            "Requesting…".to_string(),
                            "GitHub Copilot: Requesting inline completion…".to_string(),
                        )
                    } else {
                        (
                            IconName::Copilot,
                            Color::Default,
                            false,
                            "Ready".to_string(),
                            "GitHub Copilot: Ready".to_string(),
                        )
                    }
                }
            }
        }
    }

    impl StatusItemView for CopilotStatusButton {
        fn set_active_pane_item(
            &mut self,
            item: Option<&dyn ItemHandle>,
            _window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.sync_copilot_entity(cx);
            if let Some(editor) = item.and_then(|item| item.act_as::<Editor>(cx)) {
                self._editor_subscription =
                    Some(cx.observe(&editor, Self::update_active_editor));
                self.update_active_editor(editor, cx);
            } else {
                self.editor_focus_handle = None;
                self.editor_show_predictions = true;
                self._editor_subscription = None;
                cx.notify();
            }
        }

        fn hide_setting(&self, _: &App) -> Option<HideStatusItem> {
            None
        }
    }

    impl Render for CopilotStatusButton {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (icon_name, color, animate, status_summary, tooltip_text) =
                self.status_display(cx);
            let enabled = is_copilot_enabled(cx);
            let all_settings = all_language_settings(None, cx);
            let globally_enabled = all_settings.show_edit_predictions(None, cx);
            let nes_enabled = all_settings
                .edit_predictions
                .copilot
                .enable_next_edit_suggestions
                .unwrap_or(true);
            let editor_show_predictions = self.editor_show_predictions;
            let editor_focus_handle = self.editor_focus_handle.clone();
            let is_authorized = self
                .copilot
                .as_ref()
                .is_some_and(|copilot| copilot.read(cx).is_authenticated());
            let fs = self.fs.clone();
            let copilot = self.copilot.clone();
            let this_entity = cx.entity().downgrade();

            let trigger = IconButton::new("copilot-status-button", icon_name)
                .icon_size(IconSize::Small)
                .icon_color(color)
                .when(animate, |button| {
                    button.style(ButtonStyle::Tinted(TintColor::Accent))
                })
                .toggle_state(self.popover_menu_handle.is_deployed());

            PopoverMenu::new("copilot-status-menu")
                .trigger_with_tooltip(trigger, Tooltip::text(tooltip_text))
                .anchor(Anchor::BottomRight)
                .with_handle(self.popover_menu_handle.clone())
                .menu(move |window, cx| {
                    let fs = fs.clone();
                    let copilot = copilot.clone();
                    let this_entity = this_entity.clone();
                    let status_summary = status_summary.clone();
                    let editor_focus_handle = editor_focus_handle.clone();

                    Some(ContextMenu::build(window, cx, move |menu, _, _| {
                        let mut menu = menu.header(format!("GitHub Copilot — {status_summary}"));

                        if enabled {
                            menu = menu.item(
                                ContextMenuEntry::new("Show Predictions (All Files)")
                                    .toggleable(IconPosition::Start, globally_enabled)
                                    .action(workspace::ToggleEditPrediction.boxed_clone())
                                    .handler(|window, cx| {
                                        window.dispatch_action(
                                            workspace::ToggleEditPrediction.boxed_clone(),
                                            cx,
                                        );
                                    }),
                            );

                            if let Some(editor_focus_handle) = editor_focus_handle.clone() {
                                menu = menu.item(
                                    ContextMenuEntry::new("Show Predictions (This Buffer)")
                                        .toggleable(IconPosition::Start, editor_show_predictions)
                                        .disabled(!globally_enabled)
                                        .action(Box::new(editor::actions::ToggleEditPrediction))
                                        .handler(move |window, cx| {
                                            editor_focus_handle.dispatch_action(
                                                &editor::actions::ToggleEditPrediction,
                                                window,
                                                cx,
                                            );
                                        }),
                                );
                            }

                            menu = menu.toggleable_entry(
                                "Next Edit Suggestions (NES)",
                                nes_enabled,
                                IconPosition::Start,
                                None,
                                {
                                    let fs = fs.clone();
                                    move |_, cx| {
                                        update_settings_file(fs.clone(), cx, move |settings, _| {
                                            settings
                                                .project
                                                .all_languages
                                                .edit_predictions
                                                .get_or_insert_default()
                                                .copilot
                                                .get_or_insert_default()
                                                .enable_next_edit_suggestions =
                                                Some(!nes_enabled);
                                        });
                                    }
                                },
                            );

                            menu = menu.separator();

                            if !is_authorized {
                                menu = menu.entry("Sign in to GitHub", None, {
                                    let copilot = copilot.clone();
                                    let this_entity = this_entity.clone();
                                    move |window, cx| {
                                        if let Some(copilot) = copilot.clone() {
                                            copilot_ui::initiate_sign_in(copilot, window, cx);
                                        } else {
                                            let app_state = AppState::global(cx);
                                            if let Some(auth) =
                                                GlobalCopilotAuth::try_get_or_init(app_state, cx)
                                            {
                                                _ = this_entity.update(cx, |this, cx| {
                                                    this.sync_copilot_entity(cx);
                                                });
                                                copilot_ui::initiate_sign_in(auth.0, window, cx);
                                            }
                                        }
                                    }
                                });
                            } else {
                                menu = menu.entry("Sign out of GitHub", None, {
                                    let copilot = copilot.clone();
                                    move |window, cx| {
                                        if let Some(copilot) = copilot.clone() {
                                            copilot_ui::initiate_sign_out(copilot, window, cx);
                                        } else if let Some(auth) = GlobalCopilotAuth::try_global(cx)
                                        {
                                            copilot_ui::initiate_sign_out(
                                                auth.0.clone(),
                                                window,
                                                cx,
                                            );
                                        }
                                    }
                                });
                            }

                            menu = menu
                                .action("Restart Copilot Server", Box::new(Restart))
                                .entry("Stop Copilot Server", None, {
                                    let fs = fs.clone();
                                    move |_, cx| {
                                        update_settings_file(fs.clone(), cx, move |settings, _| {
                                            settings
                                                .project
                                                .all_languages
                                                .edit_predictions
                                                .get_or_insert_default()
                                                .provider = Some(EditPredictionProvider::None);
                                        });
                                    }
                                });
                        } else {
                            menu = menu
                                .entry("Enable GitHub Copilot", None, {
                                    let fs = fs.clone();
                                    move |_, cx| {
                                        update_settings_file(fs.clone(), cx, move |settings, _| {
                                            settings
                                                .project
                                                .all_languages
                                                .edit_predictions
                                                .get_or_insert_default()
                                                .provider = Some(EditPredictionProvider::Copilot);
                                        });
                                    }
                                })
                                .toggleable_entry(
                                    "Next Edit Suggestions (NES)",
                                    nes_enabled,
                                    IconPosition::Start,
                                    None,
                                    {
                                        let fs = fs.clone();
                                        move |_, cx| {
                                            update_settings_file(
                                                fs.clone(),
                                                cx,
                                                move |settings, _| {
                                                    settings
                                                        .project
                                                        .all_languages
                                                        .edit_predictions
                                                        .get_or_insert_default()
                                                        .copilot
                                                        .get_or_insert_default()
                                                        .enable_next_edit_suggestions =
                                                        Some(!nes_enabled);
                                                },
                                            );
                                        }
                                    },
                                );
                        }

                        menu.separator()
                            .action("Reinstall Copilot Server", Box::new(Reinstall))
                            .action(
                                "Configure GitHub Copilot…",
                                Box::new(zed_actions::OpenSettings),
                            )
                    }))
                })
        }
    }
}

#[cfg(all(feature = "copilot-inline", not(feature = "ai")))]
pub use copilot_only::{CopilotStatusButton, init};
