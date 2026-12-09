use std::{collections::HashMap, ops::Range, sync::Arc, time::Duration};

use editor::{
    Anchor, Editor, EditorEvent, HighlightKey, MultiBufferOffset, ToOffset as _,
};
use gpui::{
    App, AppContext as _, Entity, FontWeight, Global, HighlightStyle, Subscription, Task,
    WeakEntity,
};
use theme::{ActiveTheme as _, GlobalTheme};
use ui::SharedString;

use crate::parser::{TabularFormat, parse_delimited_text_with_positions};

const MAX_RAINBOW_BYTES: usize = 2 * 1024 * 1024;
const RAINBOW_EDIT_DEBOUNCE: Duration = Duration::from_millis(150);

struct RainbowCsvEditorState {
    enabled: bool,
    headers: Arc<[SharedString]>,
    current_column: Option<(usize, SharedString)>,
    delimiter: char,
    refresh_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(Default)]
pub struct RainbowCsvRegistry {
    editors: HashMap<WeakEntity<Editor>, RainbowCsvEditorState>,
}

#[derive(Clone)]
struct GlobalRainbowCsvRegistry(Entity<RainbowCsvRegistry>);

impl Global for GlobalRainbowCsvRegistry {}

pub(crate) fn init(cx: &mut App) {
    let registry = cx.new(|_| RainbowCsvRegistry::default());
    cx.set_global(GlobalRainbowCsvRegistry(registry.clone()));

    cx.observe_new({
        let registry = registry.clone();
        move |editor: &mut Editor, _window, cx| {
            if !editor.mode().is_full() {
                return;
            }
            let is_delimited = editor
                .buffer()
                .read(cx)
                .as_singleton()
                .and_then(|buffer| buffer.read(cx).file())
                .and_then(|file| std::path::Path::new(file.file_name(cx)).extension()?.to_str())
                .and_then(TabularFormat::from_extension)
                .is_some_and(|format| {
                    matches!(
                        format,
                        TabularFormat::Csv
                            | TabularFormat::Tsv
                            | TabularFormat::Psv
                            | TabularFormat::Ssv
                    )
                });
            if !is_delimited {
                return;
            }
            let registry = registry.clone();
            let weak_editor = cx.entity().downgrade();
            cx.defer(move |cx| {
                if let Some(editor_entity) = weak_editor.upgrade() {
                    register_editor(&registry, &editor_entity, cx);
                }
            });
        }
    })
    .detach();

    cx.observe_global::<GlobalTheme>({
        let registry = registry;
        move |cx| {
            let editors: Vec<Entity<Editor>> = registry
                .read(cx)
                .editors
                .iter()
                .filter_map(|(weak, state)| state.enabled.then(|| weak.upgrade()).flatten())
                .collect();
            for editor in editors {
                schedule_refresh(&registry, &editor, false, cx);
            }
        }
    })
    .detach();
}

pub fn observe_rainbow_csv(cx: &App) -> Option<Entity<RainbowCsvRegistry>> {
    cx.try_global::<GlobalRainbowCsvRegistry>()
        .map(|global| global.0.clone())
}

pub fn is_delimited_file(editor: &Entity<Editor>, cx: &App) -> bool {
    matches!(
        TabularFormat::from_editor(editor, cx),
        Some(TabularFormat::Csv | TabularFormat::Tsv | TabularFormat::Psv | TabularFormat::Ssv)
    )
}

pub fn is_rainbow_csv_enabled(editor: &Entity<Editor>, cx: &App) -> bool {
    if !is_delimited_file(editor, cx) {
        return false;
    }
    cx.try_global::<GlobalRainbowCsvRegistry>()
        .and_then(|global| global.0.read(cx).editors.get(&editor.downgrade()))
        .is_some_and(|state| state.enabled)
}

pub fn active_csv_column(editor: &Entity<Editor>, cx: &App) -> Option<(usize, SharedString)> {
    let global = cx.try_global::<GlobalRainbowCsvRegistry>()?;
    let state = global.0.read(cx).editors.get(&editor.downgrade())?;
    if !state.enabled {
        return None;
    }
    state.current_column.clone()
}

pub fn toggle_rainbow_csv(editor: Entity<Editor>, cx: &mut App) {
    if !is_delimited_file(&editor, cx) {
        return;
    }
    let Some(registry) = cx
        .try_global::<GlobalRainbowCsvRegistry>()
        .map(|global| global.0.clone())
    else {
        return;
    };

    if !registry
        .read(cx)
        .editors
        .contains_key(&editor.downgrade())
    {
        register_editor(&registry, &editor, cx);
        return;
    }

    let now_enabled = registry.update(cx, |registry, cx| {
        let Some(state) = registry.editors.get_mut(&editor.downgrade()) else {
            return false;
        };
        state.enabled = !state.enabled;
        if !state.enabled {
            state.refresh_task = None;
            state.current_column = None;
        }
        cx.notify();
        state.enabled
    });

    if now_enabled {
        schedule_refresh(&registry, &editor, false, cx);
    } else {
        editor.update(cx, |editor, cx| {
            editor.clear_highlights_with(&mut |key| matches!(key, HighlightKey::RainbowCsv(_)), cx);
        });
    }
}

fn register_editor(
    registry: &Entity<RainbowCsvRegistry>,
    editor: &Entity<Editor>,
    cx: &mut App,
) {
    let weak_editor = editor.downgrade();
    if registry.read(cx).editors.contains_key(&weak_editor) {
        return;
    }

    let sub_events = cx.subscribe(editor, {
        let registry = registry.clone();
        move |editor, event: &EditorEvent, cx| match event {
            EditorEvent::BufferEdited | EditorEvent::Edited { .. } => {
                let enabled = registry
                    .read(cx)
                    .editors
                    .get(&editor.downgrade())
                    .is_some_and(|state| state.enabled);
                if enabled {
                    schedule_refresh(&registry, &editor, true, cx);
                }
            }
            EditorEvent::SelectionsChanged { .. } => {
                update_cursor_column(&registry, &editor, cx);
            }
            _ => {}
        }
    });

    let sub_release = cx.observe_release(editor, {
        let registry = registry.clone();
        move |_, cx| {
            registry.update(cx, |registry, cx| {
                registry.editors.remove(&weak_editor);
                cx.notify();
            });
        }
    });

    registry.update(cx, |registry, cx| {
        registry.editors.insert(
            editor.downgrade(),
            RainbowCsvEditorState {
                enabled: true,
                headers: Arc::from([]),
                current_column: None,
                delimiter: ',',
                refresh_task: None,
                _subscriptions: vec![sub_events, sub_release],
            },
        );
        cx.notify();
    });

    schedule_refresh(registry, editor, false, cx);
}

fn schedule_refresh(
    registry: &Entity<RainbowCsvRegistry>,
    editor: &Entity<Editor>,
    debounce: bool,
    cx: &mut App,
) {
    let Some(format) = TabularFormat::from_editor(editor, cx) else {
        return;
    };
    let (multi_buffer_snapshot, text, cursor_offset) = {
        let editor_ref = editor.read(cx);
        let multi_buffer_snapshot = editor_ref.buffer().read(cx).snapshot(cx);
        let Some(singleton) = editor_ref.buffer().read(cx).as_singleton() else {
            return;
        };
        let text = singleton.read(cx).text();
        let cursor_offset = editor_ref
            .selections
            .newest_anchor()
            .head()
            .to_offset(&multi_buffer_snapshot)
            .0;
        (multi_buffer_snapshot, text, cursor_offset)
    };

    if text.len() > MAX_RAINBOW_BYTES {
        editor.update(cx, |editor, cx| {
            editor.clear_highlights_with(&mut |key| matches!(key, HighlightKey::RainbowCsv(_)), cx);
        });
        registry.update(cx, |registry, cx| {
            if let Some(state) = registry.editors.get_mut(&editor.downgrade()) {
                state.refresh_task = None;
                state.current_column = None;
                cx.notify();
            }
        });
        return;
    }

    let accents = cx.theme().accents().clone();
    let palette_len = accents.0.len().max(1);
    let weak_editor = editor.downgrade();
    let registry_handle = registry.clone();

    let task = cx.spawn({
        let weak_editor = weak_editor.clone();
        async move |cx| {
            if debounce {
                cx.background_executor().timer(RAINBOW_EDIT_DEBOUNCE).await;
            }

            let parsed = cx
                .background_spawn(async move {
                    let Some(delimiter) = format.delimiter_for_text(&text) else {
                        return None;
                    };
                    let (rows, _) = parse_delimited_text_with_positions(&text, delimiter);
                    let headers: Vec<SharedString> = rows
                        .first()
                        .map(|header_row| {
                            header_row
                                .iter()
                                .enumerate()
                                .map(|(idx, (name, _))| {
                                    let trimmed = name.trim();
                                    if trimmed.is_empty() {
                                        SharedString::from(format!("Col {}", idx + 1))
                                    } else {
                                        SharedString::from(trimmed.to_string())
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    let mut current_column: Option<(usize, SharedString)> = None;
                    let mut header_ranges_by_color: Vec<Vec<Range<Anchor>>> =
                        vec![Vec::new(); palette_len];
                    let mut body_ranges_by_color: Vec<Vec<Range<Anchor>>> =
                        vec![Vec::new(); palette_len];

                    for (row_idx, row) in rows.iter().enumerate() {
                        for (col_idx, (_, range)) in row.iter().enumerate() {
                            if current_column.is_none()
                                && cursor_offset >= range.start
                                && cursor_offset <= range.end
                            {
                                let name = headers
                                    .get(col_idx)
                                    .cloned()
                                    .unwrap_or_else(|| SharedString::from(format!("Col {}", col_idx + 1)));
                                current_column = Some((col_idx, name));
                            }

                            if range.start >= range.end {
                                continue;
                            }

                            let anchor_range = multi_buffer_snapshot
                                .anchor_before(MultiBufferOffset(range.start))
                                ..multi_buffer_snapshot.anchor_after(MultiBufferOffset(range.end));
                            let color_idx = col_idx % palette_len;
                            if row_idx == 0 {
                                header_ranges_by_color[color_idx].push(anchor_range);
                            } else {
                                body_ranges_by_color[color_idx].push(anchor_range);
                            }
                        }
                    }

                    Some((
                        delimiter,
                        Arc::<[SharedString]>::from(headers),
                        current_column,
                        header_ranges_by_color,
                        body_ranges_by_color,
                    ))
                })
                .await;

            let Some((
                delimiter,
                headers,
                current_column,
                header_ranges_by_color,
                body_ranges_by_color,
            )) = parsed
            else {
                return;
            };

            let still_enabled = cx.update(|cx| {
                registry_handle
                    .read(cx)
                    .editors
                    .get(&weak_editor)
                    .is_some_and(|state| state.enabled)
            });
            if !still_enabled {
                return;
            }

            let Some(editor_entity) = weak_editor.upgrade() else {
                return;
            };

            cx.update(|cx| {
                editor_entity.update(cx, |editor, cx| {
                    editor.clear_highlights_with(
                        &mut |key| matches!(key, HighlightKey::RainbowCsv(_)),
                        cx,
                    );
                    for (color_idx, ranges) in body_ranges_by_color.into_iter().enumerate() {
                        if !ranges.is_empty() {
                            editor.highlight_text_key(
                                HighlightKey::RainbowCsv(color_idx),
                                ranges,
                                HighlightStyle {
                                    color: Some(accents.color_for_index(color_idx as u32)),
                                    ..Default::default()
                                },
                                false,
                                cx,
                            );
                        }
                    }
                    for (color_idx, ranges) in header_ranges_by_color.into_iter().enumerate() {
                        if !ranges.is_empty() {
                            editor.highlight_text_key(
                                HighlightKey::RainbowCsv(palette_len + color_idx),
                                ranges,
                                HighlightStyle {
                                    color: Some(accents.color_for_index(color_idx as u32)),
                                    font_weight: Some(FontWeight::SEMIBOLD),
                                    ..Default::default()
                                },
                                false,
                                cx,
                            );
                        }
                    }
                });

                registry_handle.update(cx, |registry, cx| {
                    if let Some(state) = registry.editors.get_mut(&weak_editor) {
                        state.delimiter = delimiter;
                        state.headers = headers;
                        state.current_column = current_column;
                        cx.notify();
                    }
                });
            });
        }
    });

    registry.update(cx, |registry, _| {
        if let Some(state) = registry.editors.get_mut(&weak_editor) {
            state.refresh_task = Some(task);
        }
    });
}

fn update_cursor_column(
    registry: &Entity<RainbowCsvRegistry>,
    editor: &Entity<Editor>,
    cx: &mut App,
) {
    let weak_editor = editor.downgrade();
    let (enabled, delimiter, headers) = {
        let registry_ref = registry.read(cx);
        let Some(state) = registry_ref.editors.get(&weak_editor) else {
            return;
        };
        (state.enabled, state.delimiter, state.headers.clone())
    };
    if !enabled {
        return;
    }

    let next_column = {
        let editor_ref = editor.read(cx);
        let multi_buffer_snapshot = editor_ref.buffer().read(cx).snapshot(cx);
        let cursor_offset = editor_ref
            .selections
            .newest_anchor()
            .head()
            .to_offset(&multi_buffer_snapshot)
            .0;
        editor_ref.buffer().read(cx).as_singleton().map(|buffer| {
            let buffer_snapshot = buffer.read(cx).snapshot();
            let point = buffer_snapshot.offset_to_point(cursor_offset.min(buffer_snapshot.len()));
            let line_start = buffer_snapshot.point_to_offset(text::Point::new(point.row, 0));
            let line_prefix: String = buffer_snapshot
                .text_for_range(line_start..cursor_offset.min(buffer_snapshot.len()))
                .collect();
            let col_idx = count_unquoted_delimiters(&line_prefix, delimiter);
            let name = headers
                .get(col_idx)
                .cloned()
                .unwrap_or_else(|| SharedString::from(format!("Col {}", col_idx + 1)));
            (col_idx, name)
        })
    };

    registry.update(cx, |registry, cx| {
        if let Some(state) = registry.editors.get_mut(&weak_editor)
            && state.current_column != next_column
        {
            state.current_column = next_column;
            cx.notify();
        }
    });
}

fn count_unquoted_delimiters(line_prefix: &str, delimiter: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0usize;
    let mut chars = line_prefix.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            c if c == delimiter && !in_quotes => {
                count += 1;
            }
            _ => {}
        }
    }
    count
}
