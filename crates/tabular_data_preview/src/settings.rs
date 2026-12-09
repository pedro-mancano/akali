#[derive(Default, Clone, Copy, PartialEq)]
pub enum RowRenderMechanism {
    /// More correct for multiline content, but slower.
    #[default]
    VariableList,
    /// Default behaviour for now while resizable columns are being stabilized.
    #[cfg_attr(not(feature = "dev-tools"), expect(dead_code))]
    UniformList,
}

#[derive(Default, Clone, Copy)]
pub enum VerticalAlignment {
    /// Align text to the top of cells
    #[default]
    Top,
    /// Center text vertically in cells
    Center,
}

#[derive(Default, Clone, Copy)]
pub enum RowIdentifiers {
    /// Show original line numbers from the source file
    #[default]
    SrcLines,
    /// Show sequential row numbers starting from 1
    RowNum,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub enum FilterSortOrder {
    /// Sort alphabetically (A→Z), then by number of occurrences descending within ties
    #[default]
    AlphaThenCount,
    /// Sort by number of occurrences descending, then alphabetically within ties
    CountThenAlpha,
}

#[derive(Clone)]
pub(crate) struct TableViewSettings {
    pub(crate) rendering_with: RowRenderMechanism,
    pub(crate) vertical_alignment: VerticalAlignment,
    pub(crate) numbering_type: RowIdentifiers,
    pub(crate) filter_sort_order: FilterSortOrder,
    pub(crate) show_debug_info: bool,
    #[cfg(feature = "dev-tools")]
    pub(crate) show_perf_metrics_overlay: bool,
    pub(crate) multiline_cells_enabled: bool,
    pub(crate) zebra_striping: bool,
    pub(crate) rainbow_columns: bool,
    pub(crate) colorize_cells: bool,
}

impl Default for TableViewSettings {
    fn default() -> Self {
        Self {
            rendering_with: RowRenderMechanism::default(),
            vertical_alignment: VerticalAlignment::default(),
            numbering_type: RowIdentifiers::default(),
            filter_sort_order: FilterSortOrder::default(),
            show_debug_info: false,
            #[cfg(feature = "dev-tools")]
            show_perf_metrics_overlay: false,
            multiline_cells_enabled: false,
            zebra_striping: true,
            rainbow_columns: true,
            colorize_cells: false,
        }
    }
}

impl TableViewSettings {
    /// `multiline_cells_enabled` only makes sense with `VariableList`, which
    /// supports per-row heights; `UniformList` requires every row to share one
    /// height, so multiline is never honored there regardless of the setting.
    pub(crate) fn multiline_cells_effectively_enabled(&self) -> bool {
        self.multiline_cells_enabled && self.rendering_with == RowRenderMechanism::VariableList
    }
}
