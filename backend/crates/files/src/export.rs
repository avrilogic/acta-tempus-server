//! What both exports share: the entries they are built from, and one sheet with
//! one table, as the billing template has it.

use acta_platform::{Error, Result};
use acta_rules::agent::text::cut;
use jiff::civil::{Date, date};
use rust_xlsxwriter::{
    Format, FormatAlign, Formula, Table, TableColumn, TableFunction, TableStyle, Workbook,
};

/// An entry as the exports need it; `day` is the day it starts on.
#[derive(Clone, Debug)]
pub struct ExportEntry {
    pub user_id: String,
    pub project_id: String,
    pub day: Date,
    pub duration_sec: i32,
    pub description: String,
    pub transferred: bool,
}

pub(crate) enum Cell {
    Text(String),
    Number(f64),
    /// Excel shows `result` until it calculates for itself.
    Formula {
        formula: String,
        result: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    Plain,
    Wrapped,
    Date,
}

impl Look {
    fn on(self, format: Format) -> Format {
        match self {
            Look::Plain => format,
            Look::Wrapped => format.set_text_wrap().set_align(FormatAlign::Top),
            Look::Date => format.set_num_format("dd.mm.yyyy"),
        }
    }
}

pub(crate) struct Column {
    pub name: String,
    /// As the file has it: characters with their margin.
    pub width: u32,
    pub look: Look,
    /// Summed in the totals row.
    pub summed: bool,
}

pub(crate) struct Sheet<'a> {
    pub name: &'a str,
    pub table: &'a str,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    /// `None` leaves the header to the table's style.
    pub header: Option<Format>,
    /// The sums by column as they are now; `None` for a table without totals.
    pub totals: Option<Vec<Option<f64>>>,
}

/// Most characters of a cell; Excel calls a file with more of them broken.
const CELL_MAX: usize = 32_767;

/// Text without the control characters XML cannot hold; a line ends with `\n`,
/// anything else shows as `_x000D_`.
pub(crate) fn plain(text: &str) -> String {
    let control = |c: char| c.is_ascii_control() && !matches!(c, '\t' | '\n');
    let text: String =
        text.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !control(*c)).collect();
    cut(&text, CELL_MAX).to_owned()
}

/// A day as Excel counts them, without a time of day.
pub(crate) fn excel_date_serial(day: Date) -> f64 {
    const EPOCH: Date = date(1899, 12, 30);
    (day.duration_since(EPOCH).as_hours() / 24) as f64
}

impl Sheet<'_> {
    pub fn into_xlsx(self) -> Result<Vec<u8>> {
        // Excel keeps this name for itself.
        if self.name == "History" {
            return Err(Error::fault("The sheet name \"History\" is protected"));
        }
        let mut workbook = Workbook::new();
        let ws = workbook.add_worksheet();
        ws.set_name(self.name)?;

        let mut table_columns = Vec::with_capacity(self.columns.len());
        for (column, c) in self.columns.iter().zip(0_u16..) {
            // Seven pixels to a character of Calibri 11.
            ws.set_column_width_pixels(c, column.width * 7)?;
            // Before any cell is written: cells take the look of their column.
            if column.look != Look::Plain {
                ws.set_column_format(c, &column.look.on(Format::new()))?;
            }
            let mut table_column = TableColumn::new().set_header(plain(&column.name));
            if let Some(header) = &self.header {
                table_column = table_column.set_header_format(header.clone());
            }
            if self.totals.is_some() && c == 0 {
                table_column = table_column.set_total_label("Total");
            } else if self.totals.is_some() && column.summed {
                table_column = table_column.set_total_function(TableFunction::Sum);
            }
            table_columns.push(table_column);
        }

        // Excel has no table of only a header: that one gets an empty row.
        let data = self.rows.len().max(usize::from(self.totals.is_none()));
        let last_row = u32::try_from(data + usize::from(self.totals.is_some()))?;
        let last_col = u16::try_from(self.columns.len())?.saturating_sub(1);
        let table = Table::new()
            .set_name(self.table)
            .set_style(TableStyle::Medium2)
            .set_autofilter(false)
            .set_total_row(self.totals.is_some())
            .set_columns(&table_columns);
        ws.add_table(0, 0, last_row, last_col, &table)?;

        for (row, r) in self.rows.into_iter().zip(1_u32..) {
            for (cell, c) in row.into_iter().zip(0_u16..) {
                match cell {
                    Cell::Text(text) => ws.write_string(r, c, plain(&text))?,
                    Cell::Number(n) => ws.write_number(r, c, n)?,
                    Cell::Formula { formula, result } => {
                        ws.write_formula(r, c, Formula::new(formula).set_result(result))?
                    }
                };
            }
        }
        for ((sum, column), c) in self.totals.iter().flatten().zip(&self.columns).zip(0_u16..) {
            if let Some(sum) = sum {
                let formula = format!("SUBTOTAL(109,{}[{}])", self.table, column.name);
                ws.write_formula(last_row, c, Formula::new(formula).set_result(sum.to_string()))?;
            }
        }

        ws.set_freeze_panes(1, 0)?;
        ws.set_selection(1, 0, 1, 0)?;
        ws.set_portrait();
        Ok(workbook.save_to_buffer()?)
    }
}
