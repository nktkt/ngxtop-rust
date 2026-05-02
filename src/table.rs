pub fn render_table(headers: &[String], rows: &[Vec<String>]) -> String {
    if headers.is_empty() {
        return String::new();
    }

    let mut widths: Vec<usize> = headers.iter().map(|header| header.len()).collect();
    for row in rows {
        for (idx, cell) in row.iter().enumerate() {
            if let Some(width) = widths.get_mut(idx) {
                *width = (*width).max(cell.len());
            }
        }
    }

    let numeric_columns: Vec<bool> = (0..headers.len())
        .map(|idx| {
            rows.iter().all(|row| {
                row.get(idx)
                    .map(|cell| cell.is_empty() || cell.parse::<f64>().is_ok())
                    .unwrap_or(true)
            })
        })
        .collect();

    let mut output = String::new();
    output.push_str(&render_row(headers, &widths, &numeric_columns));
    output.push('\n');
    output.push_str(&render_separator(&widths));
    for row in rows {
        output.push('\n');
        output.push_str(&render_row(row, &widths, &numeric_columns));
    }
    output
}

fn render_row(cells: &[String], widths: &[usize], numeric_columns: &[bool]) -> String {
    let mut row = String::from("|");
    for (idx, width) in widths.iter().enumerate() {
        let cell = cells.get(idx).map(String::as_str).unwrap_or("");
        if numeric_columns.get(idx).copied().unwrap_or(false) {
            row.push_str(&format!(" {:>width$} |", cell, width = width));
        } else {
            row.push_str(&format!(" {:<width$} |", cell, width = width));
        }
    }
    row
}

fn render_separator(widths: &[usize]) -> String {
    let mut separator = String::from("|");
    for (idx, width) in widths.iter().enumerate() {
        separator.push_str(&"-".repeat(width + 2));
        if idx + 1 == widths.len() {
            separator.push('|');
        } else {
            separator.push('+');
        }
    }
    separator
}
