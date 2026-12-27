#![forbid(unsafe_code)]

mod model;
mod repository;
mod sqlite;

pub use model::{
    Case, CasePage, CaseStatus, CaseSummary, CaseWithStatus, Entry, HistoryOrder, HistoryPage,
    MAX_RECORD_BYTES, NewCase, NewEntry, PublishedStatus, Reference, StatusItem,
};
pub use repository::{Error, Repository};
pub use sqlite::SqliteRepository;
pub use sqlite::{
    Addition, Change, Correction, Recall, RecallHit, RecallPage, Remember, Remembered, StatusDelta,
};
pub use sqlite::{ArchiveSummary, IndexStatus, KnowledgeIndex, SearchHit, SearchPage};
pub use sqlite::{
    CaseActivity, EntryGraph, EntryPreview, Overview, PreviewPage, RelatedEntry, TaskPage,
};
pub use sqlite::{EvidenceLocator, FollowUp, Lesson, LessonView};
