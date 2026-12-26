//! metrics-core: the typed contract of the estate metrics registry.
//!
//! Every persisted value is an `estate.data` v1 envelope; every rendered
//! number is a [`Metric`] carrying an honesty label and a source. A
//! metric without provenance is unrepresentable, by construction.

pub mod charts;
pub mod envelope;
pub mod lint;
pub mod metric;
pub mod readme;
pub mod render;

pub use envelope::{envelope, now_iso, FMT, VER};
pub use metric::{Label, Metric, MetricError, Unit};
pub use readme::{
    badges_markdown, docs_table, media_markdown, render_template, MediaItem, ReadmeSpec,
    DEFAULT_TEMPLATE,
};
pub use render::{render_block, splice, RenderError, BEGIN, BUDGET, END};
