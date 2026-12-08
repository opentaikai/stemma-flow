//! Search, data cleanup and problem tracking.

use crate::db;
use crate::db::dataclean::{self as dataclean_store, DataCleanReport, DataCleanSelection};
use crate::db::find::{self as find_store, FindResults};
use crate::db::names::{self as name_store};
use crate::db::places::{self as place_store};
use crate::db::problems as problem_store;
use crate::db::search_replace::{self as replace_store, ReplaceReport, ReplaceSelection};
use crate::error::AppError;
use crate::model::dataclean::{DataCleanPlan, build_plan};
use crate::model::search_replace::{ReplacePlan, ReplaceRequest};

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Searches every top-level record type in the active tree.
    pub(crate) fn find_everywhere(
        &self,
        query: &str,
        surname_first: bool,
    ) -> Result<FindResults, AppError> {
        let conn = self.tree.conn()?;
        Ok(find_store::find_everywhere(
            &conn,
            query,
            surname_first,
            find_store::HITS_PER_KIND,
        )?)
    }

    /// Builds a DataClean preview from the active tree.
    pub(crate) fn data_clean_plan(&self) -> Result<DataCleanPlan, AppError> {
        let conn = self.tree.conn()?;
        let tree = db::load_family_tree(&conn)?;
        let alternate_names = name_store::list_all_alternate_names(&conn)?;
        let places = place_store::list_places(&conn)?;
        Ok(build_plan(&tree.people, &alternate_names, &places))
    }

    /// Applies the selected DataClean rows and bumps the scene generation.
    pub(crate) fn apply_data_clean(
        &mut self,
        plan: &DataCleanPlan,
        selection: &DataCleanSelection,
    ) -> Result<DataCleanReport, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let report = dataclean_store::apply_plan(&mut conn, plan, selection)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success_args(
            "status.dataclean_applied",
            &[
                ("names", report.names_changed.to_string()),
                (
                    "alternate_names",
                    report.alternate_names_changed.to_string(),
                ),
                (
                    "places",
                    (report.places_renamed + report.places_merged).to_string(),
                ),
            ],
        ));
        Ok(report)
    }

    /// Applies a PlaceClean plan and bumps the scene generation.
    pub(crate) fn apply_place_clean(
        &mut self,
        plan: &DataCleanPlan,
        selection: &DataCleanSelection,
    ) -> Result<DataCleanReport, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let report = dataclean_store::apply_plan(&mut conn, plan, selection)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success_args(
            "status.placeclean_applied",
            &[
                ("places", report.places_renamed.to_string()),
                ("merges", report.places_merged.to_string()),
            ],
        ));
        Ok(report)
    }

    /// Builds a literal search-and-replace preview from the active tree.
    pub(crate) fn preview_search_replace(
        &self,
        request: &ReplaceRequest,
        surname_first: bool,
    ) -> Result<ReplacePlan, AppError> {
        let conn = self.tree.conn()?;
        Ok(replace_store::preview(&conn, request, surname_first)?)
    }

    /// Applies selected replacement rows and bumps the scene generation.
    pub(crate) fn apply_search_replace(
        &mut self,
        plan: &ReplacePlan,
        selection: &ReplaceSelection,
    ) -> Result<ReplaceReport, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let report = replace_store::apply_plan(&mut conn, plan, selection)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success_plural(
            "status.fields_replaced",
            report.total() as i64,
        ));
        Ok(report)
    }

    /// Loads the keys of problem alerts marked as not a problem.
    pub(crate) fn list_problem_dismissals(
        &self,
    ) -> Result<std::collections::HashSet<String>, AppError> {
        let conn = self.tree.conn()?;
        Ok(problem_store::list_dismissed(&conn)?)
    }

    /// Marks one problem alert as not a problem.
    pub(crate) fn dismiss_problem(&mut self, alert_key: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(problem_store::dismiss(&conn, alert_key)?)
    }

    /// Restores one dismissed problem alert.
    pub(crate) fn restore_problem(&mut self, alert_key: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(problem_store::restore(&conn, alert_key)?)
    }

    /// Restores every dismissed problem alert.
    pub(crate) fn clear_problem_dismissals(&mut self) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(problem_store::clear(&conn)?)
    }
}
