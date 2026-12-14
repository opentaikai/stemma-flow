//! Background queries for large-tree views.
//!
//! Each request owns a fresh read connection, a cancellation flag and an
//! interrupt handle. The UI stays free to paint while a search or page load
//! runs, and a newer request supersedes an older one.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use rusqlite::{Connection, InterruptHandle};

use crate::db::find::{FindPhase, FindResults, HITS_PER_KIND, find_people_by_name};
use crate::db::focused::{FocusedMode, PersonContext, load_focused_tree, load_person_context};
use crate::db::people::VitalDates;
use crate::db::people_page::{PeoplePage, PeoplePageRequest, load_people_page};
use crate::db::records::{RecordPage, RecordPageRequest, load_record_page};
use crate::db::{self, DbError, FamilyTree};

/// A completed result or progress update from a large-tree worker.
pub(super) enum LargeTreeResponse {
    SearchProgress {
        token: u64,
        phase: FindPhase,
        done: usize,
        total: usize,
    },
    Search {
        token: u64,
        result: Result<FindResults, String>,
    },
    PeoplePage {
        token: u64,
        result: Result<(PeoplePage, HashMap<String, VitalDates>), String>,
    },
    FocusedTree {
        token: u64,
        result: Result<FamilyTree, String>,
    },
    PersonContext {
        token: u64,
        result: Box<Result<Option<PersonContext>, String>>,
    },
    RecordsPage {
        token: u64,
        result: Result<RecordPage, String>,
    },
    Cancelled {
        token: u64,
    },
}

impl LargeTreeResponse {
    fn token(&self) -> u64 {
        match self {
            Self::SearchProgress { token, .. }
            | Self::Search { token, .. }
            | Self::PeoplePage { token, .. }
            | Self::FocusedTree { token, .. }
            | Self::PersonContext { token, .. }
            | Self::RecordsPage { token, .. }
            | Self::Cancelled { token } => *token,
        }
    }

    fn is_terminal(&self) -> bool {
        !matches!(self, Self::SearchProgress { .. })
    }
}

struct ActiveJob {
    token: u64,
    cancel: Arc<AtomicBool>,
    interrupt: InterruptHandle,
}

impl ActiveJob {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.interrupt.interrupt();
    }
}

/// Owns the worker channel and the currently running request per view.
pub(in crate::gui) struct LargeTreeJobs {
    tx: Sender<LargeTreeResponse>,
    rx: Receiver<LargeTreeResponse>,
    next_token: u64,
    search: Option<ActiveJob>,
    people: Option<ActiveJob>,
    focused: Option<ActiveJob>,
    context: Option<ActiveJob>,
    records: Option<ActiveJob>,
}

impl Default for LargeTreeJobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            next_token: 0,
            search: None,
            people: None,
            focused: None,
            context: None,
            records: None,
        }
    }
}

impl LargeTreeJobs {
    fn next_control(
        &mut self,
        path: &Path,
    ) -> Result<(u64, Connection, Arc<AtomicBool>, InterruptHandle), String> {
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        let conn = db::open_connection(path).map_err(|error| error.to_string())?;
        let interrupt = conn.get_interrupt_handle();
        Ok((token, conn, Arc::new(AtomicBool::new(false)), interrupt))
    }

    pub(super) fn begin_search(
        &mut self,
        path: &Path,
        query: String,
        surname_first: bool,
    ) -> Result<u64, String> {
        self.cancel_search();
        let (token, conn, cancel, interrupt) = self.next_control(path)?;
        let tx = self.tx.clone();
        let cancel_for_thread = cancel.clone();
        thread::spawn(move || {
            let progress_tx = tx.clone();
            let _ = progress_tx.send(LargeTreeResponse::SearchProgress {
                token,
                phase: FindPhase::People,
                done: 0,
                total: 1,
            });
            let result = if cancel_for_thread.load(Ordering::Relaxed) {
                Err(DbError::Cancelled)
            } else {
                find_people_by_name(&conn, &query, surname_first, HITS_PER_KIND)
            };
            let response = match result {
                Ok(results) => LargeTreeResponse::Search {
                    token,
                    result: Ok(results),
                },
                Err(DbError::Cancelled) => LargeTreeResponse::Cancelled { token },
                Err(_) if cancel_for_thread.load(Ordering::Relaxed) => {
                    LargeTreeResponse::Cancelled { token }
                }
                Err(error) => LargeTreeResponse::Search {
                    token,
                    result: Err(error.to_string()),
                },
            };
            let _ = tx.send(response);
        });
        self.search = Some(ActiveJob {
            token,
            cancel,
            interrupt,
        });
        Ok(token)
    }

    pub(super) fn begin_people_page(
        &mut self,
        path: &Path,
        request: PeoplePageRequest,
    ) -> Result<u64, String> {
        self.cancel_people();
        let (token, conn, cancel, interrupt) = self.next_control(path)?;
        let cancel_for_thread = cancel.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result: crate::db::DbResult<(PeoplePage, HashMap<String, VitalDates>)> = (|| {
                let page = load_people_page(&conn, &request)?;
                let ids: Vec<String> = page.people.iter().map(|person| person.id.clone()).collect();
                let vitals = crate::db::people::load_vital_dates_for_ids(&conn, &ids)?;
                Ok((page, vitals))
            })(
            );
            let response = match result {
                Ok(value) => LargeTreeResponse::PeoplePage {
                    token,
                    result: Ok(value),
                },
                Err(_) if cancel_for_thread.load(Ordering::Relaxed) => {
                    LargeTreeResponse::Cancelled { token }
                }
                Err(error) => LargeTreeResponse::PeoplePage {
                    token,
                    result: Err(error.to_string()),
                },
            };
            let _ = tx.send(response);
        });
        self.people = Some(ActiveJob {
            token,
            cancel,
            interrupt,
        });
        Ok(token)
    }

    pub(super) fn begin_focused_tree(
        &mut self,
        path: &Path,
        root_id: String,
        mode: FocusedMode,
        generations: usize,
    ) -> Result<u64, String> {
        self.cancel_focused();
        let (token, conn, cancel, interrupt) = self.next_control(path)?;
        let cancel_for_thread = cancel.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = load_focused_tree(&conn, &root_id, mode, generations)
                .map_err(|error| error.to_string());
            let response = match result {
                Ok(tree) => LargeTreeResponse::FocusedTree {
                    token,
                    result: Ok(tree),
                },
                Err(_) if cancel_for_thread.load(Ordering::Relaxed) => {
                    LargeTreeResponse::Cancelled { token }
                }
                Err(error) => LargeTreeResponse::FocusedTree {
                    token,
                    result: Err(error),
                },
            };
            let _ = tx.send(response);
        });
        self.focused = Some(ActiveJob {
            token,
            cancel,
            interrupt,
        });
        Ok(token)
    }

    pub(super) fn begin_person_context(
        &mut self,
        path: &Path,
        person_id: String,
        surname_first: bool,
    ) -> Result<u64, String> {
        self.cancel_context();
        let (token, conn, cancel, interrupt) = self.next_control(path)?;
        let cancel_for_thread = cancel.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = load_person_context(&conn, &person_id, surname_first)
                .map_err(|error| error.to_string());
            let response = match result {
                Ok(context) => LargeTreeResponse::PersonContext {
                    token,
                    result: Box::new(Ok(context)),
                },
                Err(_) if cancel_for_thread.load(Ordering::Relaxed) => {
                    LargeTreeResponse::Cancelled { token }
                }
                Err(error) => LargeTreeResponse::PersonContext {
                    token,
                    result: Box::new(Err(error)),
                },
            };
            let _ = tx.send(response);
        });
        self.context = Some(ActiveJob {
            token,
            cancel,
            interrupt,
        });
        Ok(token)
    }

    pub(super) fn begin_records_page(
        &mut self,
        path: &Path,
        request: RecordPageRequest,
    ) -> Result<u64, String> {
        self.cancel_records();
        let (token, conn, cancel, interrupt) = self.next_control(path)?;
        let cancel_for_thread = cancel.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = load_record_page(&conn, &request).map_err(|error| error.to_string());
            let response = match result {
                Ok(page) => LargeTreeResponse::RecordsPage {
                    token,
                    result: Ok(page),
                },
                Err(_) if cancel_for_thread.load(Ordering::Relaxed) => {
                    LargeTreeResponse::Cancelled { token }
                }
                Err(error) => LargeTreeResponse::RecordsPage {
                    token,
                    result: Err(error),
                },
            };
            let _ = tx.send(response);
        });
        self.records = Some(ActiveJob {
            token,
            cancel,
            interrupt,
        });
        Ok(token)
    }

    pub(super) fn poll(&mut self) -> Vec<LargeTreeResponse> {
        let mut responses = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(response) => {
                    self.finish(&response);
                    responses.push(response);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return responses,
            }
        }
    }

    fn finish(&mut self, response: &LargeTreeResponse) {
        if !response.is_terminal() {
            return;
        }
        let token = response.token();
        if self.search.as_ref().is_some_and(|job| job.token == token) {
            self.search = None;
        }
        if self.people.as_ref().is_some_and(|job| job.token == token) {
            self.people = None;
        }
        if self.focused.as_ref().is_some_and(|job| job.token == token) {
            self.focused = None;
        }
        if self.context.as_ref().is_some_and(|job| job.token == token) {
            self.context = None;
        }
        if self.records.as_ref().is_some_and(|job| job.token == token) {
            self.records = None;
        }
    }

    pub(super) fn cancel_search(&mut self) {
        if let Some(job) = self.search.take() {
            job.cancel();
        }
    }

    pub(super) fn cancel_people(&mut self) {
        if let Some(job) = self.people.take() {
            job.cancel();
        }
    }

    pub(super) fn cancel_focused(&mut self) {
        if let Some(job) = self.focused.take() {
            job.cancel();
        }
    }

    pub(super) fn cancel_context(&mut self) {
        if let Some(job) = self.context.take() {
            job.cancel();
        }
    }

    pub(super) fn cancel_records(&mut self) {
        if let Some(job) = self.records.take() {
            job.cancel();
        }
    }

    pub(super) fn cancel_all(&mut self) {
        self.cancel_search();
        self.cancel_people();
        self.cancel_focused();
        self.cancel_context();
        self.cancel_records();
    }
}
