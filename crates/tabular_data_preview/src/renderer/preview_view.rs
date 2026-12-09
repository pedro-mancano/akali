use ui::{Button, ButtonSize, ButtonStyle, Color, Label, LabelSize, SpinnerLabel, div, prelude::*};

use crate::{
    TableView,
    table_data_engine::sorting_by_column::SortDirection,
    types::AnyColumn,
};

use super::settings::settings_popover_menu;

impl Render for TableView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let row_height = window.pixel_snap(window.line_height().max(px(24.0)));
        if row_height != self.row_height {
            self.row_height = row_height;
            // Font size (rem size, buffer font override, ...) changed since the list was last
            // measured: existing rows and unmeasured-item height hints are now the wrong size.
            // Unlike `reset_with_uniform_height`, this preserves scroll position and keeps each
            // item's prior size as a hint rather than dropping straight to a fresh guess.
            self.list_state.remeasure();
        }
        let render_prep_start = std::time::Instant::now();
        let is_loading = self.is_loading;
        let total_cols = self.engine.contents.number_of_cols;
        let total_rows = self.engine.contents.rows.len();
        let visible_rows = self.engine.d2d_mapping().visible_row_count();
        let has_any_filters = (0..total_cols).any(|col| self.engine.has_active_filters(AnyColumn(col)));
        let sort_summary = self.engine.applied_sorting.map(|sorting| {
            let header = self
                .engine
                .contents
                .headers
                .get(sorting.col_idx)
                .and_then(|cell| cell.display_value())
                .map(|value| value.to_string())
                .unwrap_or_else(|| format!("Col {}", sorting.col_idx.0 + 1));
            let arrow = match sorting.direction {
                SortDirection::Asc => "↑",
                SortDirection::Desc => "↓",
            };
            format!("Sorted by {header} {arrow}")
        });
        let row_summary = if has_any_filters || visible_rows != total_rows {
            format!("{visible_rows} of {total_rows} rows (filtered)")
        } else {
            format!("{total_rows} rows")
        };
        let col_summary = if total_cols == 1 {
            "1 column".to_string()
        } else {
            format!("{total_cols} columns")
        };

        let table_with_settings = v_flex()
            .key_context("TableView")
            .size_full()
            .bg(theme.colors().editor_background)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::move_focused_cell))
            .on_action(cx.listener(Self::extend_selection))
            .on_action(cx.listener(Self::clear_selection))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(if is_loading || total_cols == 0 {
                        v_flex()
                            .size_full()
                            .child(
                                // Settings stay reachable even before the table (and its own
                                // header-embedded settings trigger) has anything to render.
                                h_flex()
                                    .w_full()
                                    .justify_end()
                                    .p_1()
                                    .child(settings_popover_menu(cx.entity())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .items_center()
                                    .justify_center()
                                    .text_ui(cx)
                                    .font_buffer(cx)
                                    .text_color(cx.theme().colors().text_muted)
                                    .when(is_loading, |div| {
                                        div.child(
                                            h_flex()
                                                .gap_2()
                                                .child(SpinnerLabel::new())
                                                .child("Loading…"),
                                        )
                                    })
                                    .when(!is_loading, |div| div.child("No data to display")),
                            )
                            .into_any_element()
                    } else {
                        self.create_table(&self.column_widths, cx)
                    }),
            )
            .when(!is_loading && total_cols > 0, |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1()
                        .justify_between()
                        .items_center()
                        .border_t_1()
                        .border_color(cx.theme().colors().border_variant)
                        .bg(cx.theme().colors().status_bar_background)
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Label::new(row_summary)
                                        .size(LabelSize::Small)
                                        .color(Color::Muted),
                                )
                                .child(Label::new("·").size(LabelSize::Small).color(Color::Muted))
                                .child(
                                    Label::new(col_summary)
                                        .size(LabelSize::Small)
                                        .color(Color::Muted),
                                )
                                .when_some(sort_summary, |row, summary| {
                                    row.child(
                                        Label::new("·")
                                            .size(LabelSize::Small)
                                            .color(Color::Muted),
                                    )
                                    .child(
                                        Label::new(summary)
                                            .size(LabelSize::Small)
                                            .color(Color::Muted),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .when(has_any_filters, |row| {
                                    row.child(
                                        Button::new("clear-all-table-filters", "Clear Filters")
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let cols = this.engine.contents.number_of_cols;
                                                for col in 0..cols {
                                                    this.engine
                                                        .clear_filters_for_col(AnyColumn(col));
                                                }
                                                this.apply_filter_sort(cx);
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(settings_popover_menu(cx.entity())),
                        ),
                )
            });
        self.performance_metrics.timings.insert(
            "render_prep",
            (render_prep_start.elapsed(), std::time::Instant::now()),
        );

        let div = div()
            .relative()
            .w_full()
            .h_full()
            .child(table_with_settings);

        #[cfg(feature = "dev-tools")]
        let show_perf_metrics_overlay = self.settings.show_perf_metrics_overlay;

        #[cfg(feature = "dev-tools")]
        let div = div.when(show_perf_metrics_overlay, |div| {
            div.child(self.render_performance_metrics_overlay(cx))
        });

        #[cfg(feature = "dev-tools")]
        if !show_perf_metrics_overlay {
            self.performance_metrics.rendered_indices.clear();
        }

        #[cfg(not(feature = "dev-tools"))]
        self.performance_metrics.rendered_indices.clear();

        div
    }
}
