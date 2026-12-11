use std::{collections::HashMap, sync::Arc};

use ::settings::SeedQuerySetting;
use gpui::{AppContext, Context, EventEmitter, Task, Window};
use project::search::SearchQuery;
use workspace::searchable::{Direction, SearchEvent, SearchOptions, SearchToken, SearchableItem};

use crate::{
    TableView, TabularDataPreviewPane,
    settings::RowRenderMechanism,
    types::{AnyColumn, DataRow, DisplayRow, TableLikeContent},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CellMatch {
    pub(crate) row: Option<DisplayRow>,
    pub(crate) col: AnyColumn,
}

impl EventEmitter<SearchEvent> for TableView {}
impl EventEmitter<SearchEvent> for TabularDataPreviewPane {}

fn matching_cells(
    contents: &TableLikeContent,
    mapping: &HashMap<DisplayRow, DataRow>,
    query: &SearchQuery,
) -> Vec<CellMatch> {
    let mut matches = Vec::new();
    let rows = (0..mapping.len())
        .map(DisplayRow)
        .filter_map(|row| Some((Some(row), contents.get_row(*mapping.get(&row)?)?)));
    for (row, cells) in std::iter::once((None, &contents.headers)).chain(rows) {
        for (col, cell) in cells.as_slice().iter().enumerate() {
            if cell
                .display_value()
                .is_some_and(|text| !query.search_str(text).is_empty())
            {
                matches.push(CellMatch {
                    row,
                    col: AnyColumn(col),
                });
            }
        }
    }
    matches
}

impl SearchableItem for TabularDataPreviewPane {
    type Match = CellMatch;

    fn supported_options(&self) -> SearchOptions {
        SearchOptions {
            case: true,
            word: true,
            regex: true,
            ..Default::default()
        }
    }

    fn find_matches(
        &mut self,
        query: Arc<SearchQuery>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Vec<CellMatch>> {
        if self.is_parsing || self.parse_error.is_some() {
            return Task::ready(Vec::new());
        }
        let engine = &self.table.read(cx).engine;
        let contents = engine.contents.clone();
        let mapping = engine.d2d_mapping().mapping.clone();
        cx.background_spawn(async move { matching_cells(&contents, &mapping, &query) })
    }

    fn clear_matches(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            if table.active_search_cell.take().is_some() {
                cx.notify();
            }
        });
    }

    fn update_matches(
        &mut self,
        matches: &[CellMatch],
        active: Option<usize>,
        token: SearchToken,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = active {
            self.activate_match(index, matches, token, window, cx);
        } else {
            self.clear_matches(window, cx);
        }
    }

    fn activate_match(
        &mut self,
        index: usize,
        matches: &[CellMatch],
        _: SearchToken,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(&cell) = matches.get(index) {
            self.table.update(cx, |table, cx| {
                table.active_search_cell = Some(cell);
                if let Some(row) = cell.row {
                    match table.settings.rendering_with {
                        RowRenderMechanism::VariableList => {
                            table.list_state.scroll_to_reveal_item(row.0)
                        }
                        RowRenderMechanism::UniformList => table
                            .table_interaction_state
                            .read(cx)
                            .scroll_handle
                            .scroll_to_item(row.0, gpui::ScrollStrategy::Nearest),
                    }
                }
                table.scroll_to_reveal_column(cell.col.0, window, cx);
                cx.notify();
            });
        }
    }

    fn active_match_index(
        &mut self,
        direction: Direction,
        matches: &[CellMatch],
        _: SearchToken,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let active = self.table.read(cx).active_search_cell;
        matches
            .iter()
            .position(|cell| Some(*cell) == active)
            .or_else(|| match direction {
                Direction::Next => (!matches.is_empty()).then_some(0),
                Direction::Prev => matches.len().checked_sub(1),
            })
    }

    fn query_suggestion(
        &mut self,
        _: Option<SeedQuerySetting>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> String {
        String::new()
    }

    fn select_matches(
        &mut self,
        _: &[CellMatch],
        _: SearchToken,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    fn replace(
        &mut self,
        _: &CellMatch,
        _: &SearchQuery,
        _: SearchToken,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TableCell;
    use ui::table_row::TableRow;

    #[test]
    fn finds_each_matching_cell_once_in_display_order() -> anyhow::Result<()> {
        let row = |values: [&str; 2]| {
            TableRow::from_vec(
                values
                    .map(|value| TableCell::Generated(value.to_owned().into()))
                    .to_vec(),
                2,
            )
        };
        let headers = row(["ID", "Match"]);
        let rows = vec![
            row(["match match", "x"]),
            row(["hidden match", "x"]),
            row(["x", "MATCH"]),
        ];
        let query = SearchQuery::text(
            "match",
            false,
            false,
            false,
            Default::default(),
            Default::default(),
            false,
            None,
        )?;
        let contents = TableLikeContent {
            headers,
            rows,
            number_of_cols: 2,
            ..Default::default()
        };
        let mapping = HashMap::from([(DisplayRow(0), DataRow(2)), (DisplayRow(1), DataRow(0))]);
        let matches = matching_cells(&contents, &mapping, &query);
        assert_eq!(
            matches,
            [
                CellMatch {
                    row: None,
                    col: AnyColumn(1)
                },
                CellMatch {
                    row: Some(DisplayRow(0)),
                    col: AnyColumn(1)
                },
                CellMatch {
                    row: Some(DisplayRow(1)),
                    col: AnyColumn(0)
                },
            ]
        );
        Ok(())
    }
}
