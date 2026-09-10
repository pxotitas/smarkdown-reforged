use crate::config::ThemeConfig;
use crate::table::{self, Table};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

fn display_width_char(c: char) -> usize {
    let cp = c as u32;
    if cp == 0xFE0F || cp == 0x20E3 {
        return 0;
    }
    if (0x1F1E6..=0x1F1FF).contains(&cp) || (0xFF00..=0xFFEF).contains(&cp) {
        return 2;
    }
    UnicodeWidthChar::width(c).unwrap_or(1)
}

fn display_width_str(s: &str) -> usize {
    s.chars().map(display_width_char).sum()
}

/// Turns letters into big emoji "tile" glyphs and digits into keycap glyphs, so headings
/// render noticeably larger instead of just bold/colored text.
fn to_giant_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'a'..='z' | 'A'..='Z' => {
                let idx = c.to_ascii_uppercase() as u32 - 'A' as u32;
                if let Some(glyph) = char::from_u32(0x1F1E6 + idx) {
                    out.push(glyph);
                    out.push(' ');
                } else {
                    out.push(c);
                }
            }
            '0'..='9' => {
                out.push(c);
                out.push('\u{FE0F}');
                out.push('\u{20E3}');
                out.push(' ');
            }
            ' ' => out.push_str("   "),
            other => {
                out.push(other);
                out.push(' ');
            }
        }
    }
    out.trim_end().to_string()
}

/// Converts to Unicode fullwidth forms for a wider/heavier look, used for H2.
fn to_fullwidth(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '!'..='~' => char::from_u32(0xFEE0 + c as u32).unwrap_or(c),
            ' ' => '\u{3000}',
            other => other,
        })
        .collect()
}

fn parse_div_align(tag_line: &str) -> Align {
    let lower = tag_line.to_lowercase();
    if lower.contains("center") {
        Align::Center
    } else if lower.contains("right") {
        Align::Right
    } else {
        Align::Left
    }
}

fn justify_line(line: Line<'static>, align: Align, width: usize) -> Line<'static> {
    if matches!(align, Align::Left) {
        return line;
    }
    let content_w: usize = line
        .spans
        .iter()
        .map(|s| display_width_str(&s.content))
        .sum();
    if content_w >= width {
        return line;
    }
    let pad = width - content_w;
    let left_pad = match align {
        Align::Center => pad / 2,
        Align::Right => pad,
        Align::Left => 0,
    };
    if left_pad == 0 {
        return line;
    }
    let mut spans = vec![Span::raw(" ".repeat(left_pad))];
    spans.extend(line.spans);
    Line::from(spans)
}

pub fn highlight_line<'a>(line: &'a str, theme: &ThemeConfig) -> Vec<Span<'a>> {
    let fg = theme.fg.resolve();
    let base = Style::default().fg(fg);

    if line.trim_start().starts_with('#') {
        return vec![Span::styled(
            line,
            Style::default()
                .fg(theme.heading.resolve())
                .add_modifier(Modifier::BOLD),
        )];
    }
    if line.trim_start().starts_with('>') {
        return vec![Span::styled(
            line,
            Style::default()
                .fg(theme.quote.resolve())
                .add_modifier(Modifier::ITALIC),
        )];
    }

    highlight_inline(line, theme, base, true)
}

fn highlight_inline<'a>(
    line: &'a str,
    theme: &ThemeConfig,
    base: Style,
    keep_markers: bool,
) -> Vec<Span<'a>> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    let mut start = 0usize;

    macro_rules! flush_plain {
        ($end:expr) => {
            if $end > start {
                spans.push(Span::styled(&line[start..$end], base));
            }
        };
    }

    while i < bytes.len() {
        if line[i..].starts_with("**") {
            if let Some(end) = line[i + 2..].find("**") {
                flush_plain!(i);
                let full = &line[i..i + 2 + end + 2];
                let text = if keep_markers {
                    full
                } else {
                    &full[2..full.len() - 2]
                };
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.bold.resolve())
                        .add_modifier(Modifier::BOLD),
                ));
                i += 2 + end + 2;
                start = i;
                continue;
            }
        }
        if bytes[i] == b'[' {
            if let Some(bracket_end) = line[i + 1..].find(']') {
                let text_end = i + 1 + bracket_end;
                if bytes.get(text_end + 1) == Some(&b'(') {
                    if let Some(paren_len) = line[text_end + 2..].find(')') {
                        let paren_end = text_end + 2 + paren_len;
                        flush_plain!(i);
                        let link_text = &line[i + 1..text_end];
                        let full = &line[i..=paren_end];
                        let text = if keep_markers { full } else { link_text };
                        spans.push(Span::styled(
                            text,
                            Style::default()
                                .fg(theme.link.resolve())
                                .add_modifier(Modifier::UNDERLINED),
                        ));
                        i = paren_end + 1;
                        start = i;
                        continue;
                    }
                }
            }
        }
        if bytes[i] == b'`' {
            if let Some(end) = line[i + 1..].find('`') {
                flush_plain!(i);
                let full = &line[i..i + 1 + end + 1];
                let text = if keep_markers {
                    full
                } else {
                    &full[1..full.len() - 1]
                };
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.code.resolve())
                        .bg(theme.code_bg.resolve()),
                ));
                i += 1 + end + 1;
                start = i;
                continue;
            }
        }

        if (bytes[i] == b'*' || bytes[i] == b'_') && !line[i..].starts_with("**") {
            let marker = bytes[i] as char;
            if let Some(end) = line[i + 1..].find(marker) {
                flush_plain!(i);
                let full = &line[i..i + 1 + end + 1];
                let text = if keep_markers {
                    full
                } else {
                    &full[1..full.len() - 1]
                };
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.italic.resolve())
                        .add_modifier(Modifier::ITALIC),
                ));
                i += 1 + end + 1;
                start = i;
                continue;
            }
        }
        let step = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += step;
    }
    flush_plain!(line.len());
    if spans.is_empty() {
        spans.push(Span::styled(line, base));
    }
    spans
}

pub fn render_markdown(
    lines: &[String],
    theme: &ThemeConfig,
    width: u16,
    tables: &[Table],
) -> Vec<Line<'static>> {
    let mut output: Vec<Line<'static>> = Vec::new();
    let w = width as usize;
    let mut i = 0;
    let mut in_code_block = false;
    let mut code_block_lines: Vec<String> = Vec::new();
    let mut code_block_lang = String::new();

    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim();

        if let Some(t) = tables.iter().find(|t| i >= t.start && i < t.end) {
            add_blank(&mut output);
            output.push(table::render_row(t, i, theme));
            i += 1;
            continue;
        }

        if trimmed.starts_with("```") {
            if in_code_block {
                if !code_block_lines.is_empty() {
                    render_code_block(&code_block_lines, &code_block_lang, theme, w, &mut output);
                    code_block_lines.clear();
                }
                in_code_block = false;
            } else {
                in_code_block = true;
                code_block_lang = trimmed.trim_start_matches('`').to_string();
                add_blank(&mut output);
            }
            i += 1;
            continue;
        }

        if in_code_block {
            code_block_lines.push(line.clone());
            i += 1;
            continue;
        }

        if trimmed.is_empty() {
            if !output.is_empty() {
                output.push(Line::from(""));
            }
            i += 1;
            continue;
        }

        if trimmed.starts_with("<!--") {
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("### ") {
            add_blank(&mut output);
            render_h3(rest.trim(), theme, &mut output);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            add_blank(&mut output);
            render_h2(rest.trim(), theme, w, &mut output);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            add_blank(&mut output);
            render_h1(rest.trim(), theme, w, &mut output);
            i += 1;
            continue;
        }

        if is_horizontal_rule(trimmed) {
            add_blank(&mut output);
            render_hr(theme, w, &mut output);
            i += 1;
            continue;
        }

        if trimmed.eq_ignore_ascii_case("<hr>") || trimmed.eq_ignore_ascii_case("<hr/>") {
            add_blank(&mut output);
            render_hr(theme, w, &mut output);
            i += 1;
            continue;
        }

        if trimmed.eq_ignore_ascii_case("<div>") || trimmed.starts_with("<div ") {
            let align = parse_div_align(trimmed);
            i += 1;
            let mut inner_lines: Vec<String> = Vec::new();
            let mut depth = 1;
            while i < lines.len() {
                let t = lines[i].trim();
                if t.eq_ignore_ascii_case("<div>") || t.starts_with("<div ") {
                    depth += 1;
                } else if t.eq_ignore_ascii_case("</div>") {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                inner_lines.push(lines[i].clone());
                i += 1;
            }
            let inner_tables = table::detect_tables(&inner_lines);
            let inner_rendered = render_markdown(&inner_lines, theme, width, &inner_tables);
            add_blank(&mut output);
            for line in inner_rendered {
                output.push(justify_line(line, align, w));
            }
            continue;
        }
        if trimmed.eq_ignore_ascii_case("</div>") {
            i += 1;
            continue;
        }

        if trimmed.starts_with('>') {
            add_blank(&mut output);
            let mut quote_lines: Vec<String> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let qline = lines[i].trim_start();
                let qline = qline.strip_prefix('>').unwrap_or(qline);
                let qline = qline.strip_prefix(' ').unwrap_or(qline);
                quote_lines.push(qline.to_string());
                i += 1;
            }
            render_blockquote(&quote_lines, theme, &mut output);
            continue;
        }

        if is_unordered_list_item(trimmed) {
            add_blank(&mut output);
            let mut items: Vec<(String, String)> = Vec::new();
            while i < lines.len() && is_unordered_list_item(lines[i].trim()) {
                let lt = lines[i].trim();
                let (_marker, content) = parse_unordered_list_item(lt);
                items.push(("_".to_string(), content));
                i += 1;
            }
            render_list(&items, false, theme, &mut output);
            continue;
        }

        if is_ordered_list_item(trimmed) {
            add_blank(&mut output);
            let mut items: Vec<(String, String)> = Vec::new();
            while i < lines.len() && is_ordered_list_item(lines[i].trim()) {
                let lt = lines[i].trim();
                let (marker, content) = parse_ordered_list_item(lt);
                items.push((marker, content));
                i += 1;
            }
            render_list(&items, true, theme, &mut output);
            continue;
        }

        let mut para_lines: Vec<String> = Vec::new();
        while i < lines.len() {
            let lt = lines[i].trim();
            if lt.is_empty()
                || lt.starts_with('#')
                || lt.starts_with("```")
                || lt.starts_with('>')
                || is_unordered_list_item(lt)
                || is_ordered_list_item(lt)
                || is_horizontal_rule(lt)
                || lt.eq_ignore_ascii_case("<hr>")
                || lt.eq_ignore_ascii_case("<hr/>")
                || lt.eq_ignore_ascii_case("<div>")
                || lt.starts_with("<div ")
                || lt.eq_ignore_ascii_case("</div>")
                || lt.starts_with("<!--")
                || tables.iter().any(|t| i >= t.start && i < t.end)
            {
                break;
            }
            para_lines.push(lines[i].clone());
            i += 1;
        }
        if !para_lines.is_empty() {
            add_blank(&mut output);
            render_paragraph(&para_lines, theme, &mut output);
        }
    }

    if in_code_block && !code_block_lines.is_empty() {
        render_code_block(&code_block_lines, &code_block_lang, theme, w, &mut output);
    }

    output
}

fn add_blank(output: &mut Vec<Line<'static>>) {
    if !output.is_empty() {
        output.push(Line::from(""));
    }
}

fn is_horizontal_rule(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 3 {
        return false;
    }
    let c = t.chars().next().unwrap();
    (c == '-' || c == '*' || c == '_') && t.chars().all(|ch| ch == c || ch == ' ')
}

fn is_unordered_list_item(line: &str) -> bool {
    let t = line.trim();
    (t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ")) && t.len() > 2
}

fn is_ordered_list_item(line: &str) -> bool {
    let t = line.trim();
    let bytes = t.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx == 0 || idx == bytes.len() {
        return false;
    }
    bytes.get(idx) == Some(&b'.') && bytes.get(idx + 1) == Some(&b' ')
}

fn parse_unordered_list_item(line: &str) -> (String, String) {
    let t = line.trim();
    let marker: String = t.chars().take(2).collect();
    let content = t[marker.len()..].trim_start().to_string();
    (marker, content)
}

fn parse_ordered_list_item(line: &str) -> (String, String) {
    let t = line.trim();
    let dot_idx = t.find('.').unwrap();
    let marker: String = t.chars().take(dot_idx + 1).collect();
    let content = t[marker.len()..].trim_start().to_string();
    (marker, content)
}

fn render_h1(text: &str, theme: &ThemeConfig, width: usize, output: &mut Vec<Line<'static>>) {
    let big = to_giant_text(text.trim());
    let inner_w = width.saturating_sub(4).max(10);
    let content = format!(" {} ", big);
    let content_w = display_width_str(&content);

    let content = if content_w > inner_w {
        let mut truncated = String::new();
        let mut w = 2;
        for ch in big.chars() {
            let cw = display_width_char(ch);
            if w + cw > inner_w {
                break;
            }
            truncated.push(ch);
            w += cw;
        }
        format!(" {} ", truncated.trim_end())
    } else {
        let pad = inner_w - content_w;
        let left = pad / 2;
        let right = pad - left;
        format!("{}{}{}", " ".repeat(left), content, " ".repeat(right))
    };

    let border_w = display_width_str(&content) + 2;
    let top = format!("╔{}╗", "═".repeat(border_w));
    let middle = format!("║{}║", content);
    let bottom = format!("╚{}╝", "═".repeat(border_w));

    let border_style = Style::default()
        .fg(theme.heading.resolve())
        .add_modifier(Modifier::BOLD);
    let text_style = Style::default()
        .fg(theme.heading.resolve())
        .add_modifier(Modifier::BOLD);

    output.push(Line::from(Span::styled(top, border_style)));
    output.push(Line::from(Span::styled(middle, text_style)));
    output.push(Line::from(Span::styled(bottom, border_style)));
}

fn render_h2(text: &str, theme: &ThemeConfig, width: usize, output: &mut Vec<Line<'static>>) {
    let big = to_fullwidth(text.trim());
    let inner_w = width.saturating_sub(4).max(10);
    let content = format!(" {} ", big);
    let content_w = display_width_str(&content);

    let content = if content_w > inner_w {
        let mut truncated = String::new();
        let mut w = 2;
        for ch in big.chars() {
            let cw = display_width_char(ch);
            if w + cw > inner_w {
                break;
            }
            truncated.push(ch);
            w += cw;
        }
        format!(" {} ", truncated.trim_end())
    } else {
        let pad = inner_w - content_w;
        let left = pad / 2;
        let right = pad - left;
        format!("{}{}{}", " ".repeat(left), content, " ".repeat(right))
    };

    let border_w = display_width_str(&content) + 2;
    let top = "━".repeat(border_w);
    let bottom = "━".repeat(border_w);

    let border_style = Style::default()
        .fg(theme.heading.resolve())
        .add_modifier(Modifier::BOLD);
    let text_style = Style::default()
        .fg(theme.heading.resolve())
        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);

    output.push(Line::from(Span::styled(top, border_style)));
    output.push(Line::from(Span::styled(content, text_style)));
    output.push(Line::from(Span::styled(bottom, border_style)));
}

fn render_h3(text: &str, theme: &ThemeConfig, output: &mut Vec<Line<'static>>) {
    let style = Style::default()
        .fg(theme.heading.resolve())
        .add_modifier(Modifier::BOLD);
    output.push(Line::from(Span::styled(
        format!("  ▸ {}", text.trim()),
        style,
    )));
}

fn render_hr(theme: &ThemeConfig, width: usize, output: &mut Vec<Line<'static>>) {
    let style = Style::default().fg(theme.quote.resolve());
    let rule = "─".repeat(width);
    output.push(Line::from(Span::styled(rule, style)));
}

fn render_blockquote(lines: &[String], theme: &ThemeConfig, output: &mut Vec<Line<'static>>) {
    let bar_style = Style::default().fg(theme.quote.resolve());
    let text_style = Style::default()
        .fg(theme.quote.resolve())
        .add_modifier(Modifier::ITALIC);

    for line in lines {
        for part in split_html_br(line) {
            let mut spans = vec![Span::styled("│ ", bar_style)];
            let inline = highlight_inline_owned(&part, theme, text_style);
            spans.extend(inline);
            output.push(Line::from(spans));
        }
    }
}

fn render_list(
    items: &[(String, String)],
    ordered: bool,
    theme: &ThemeConfig,
    output: &mut Vec<Line<'static>>,
) {
    let bullet_style = Style::default().fg(theme.accent.resolve());
    let text_style = Style::default().fg(theme.fg.resolve());
    let check_style = Style::default()
        .fg(theme.accent.resolve())
        .add_modifier(Modifier::BOLD);

    let num_width = if ordered {
        items.len().to_string().len()
    } else {
        0
    };

    for (i, (marker, content)) in items.iter().enumerate() {
        let mut bullet = if ordered {
            format!("{:>width$}. ", i + 1, width = num_width)
        } else {
            let _ = marker;
            "  • ".to_string()
        };

        let mut content = content.as_str();
        if let Some(rest) = content.strip_prefix("[ ] ") {
            bullet.push_str("☐ ");
            content = rest;
        } else if let Some(rest) = content
            .strip_prefix("[x] ")
            .or_else(|| content.strip_prefix("[X] "))
        {
            bullet.push_str("☑ ");
            content = rest;
        }

        let indent = " ".repeat(display_width_str(&bullet));
        let checked = bullet.ends_with("☑ ");
        for (pidx, part) in split_html_br(content).into_iter().enumerate() {
            let mut spans = if pidx == 0 {
                vec![Span::styled(bullet.clone(), bullet_style)]
            } else {
                vec![Span::styled(indent.clone(), bullet_style)]
            };
            let style = if pidx == 0 && checked {
                check_style
            } else {
                text_style
            };
            let inline = highlight_inline_owned(&part, theme, style);
            spans.extend(inline);
            output.push(Line::from(spans));
        }
    }
}

fn render_paragraph(lines: &[String], theme: &ThemeConfig, output: &mut Vec<Line<'static>>) {
    let style = Style::default().fg(theme.fg.resolve());

    for (idx, line) in lines.iter().enumerate() {
        let parts = split_html_br(line);
        for (pidx, part) in parts.iter().enumerate() {
            let mut spans = Vec::new();
            if idx > 0 && pidx == 0 {
                spans.push(Span::styled("  ", style));
            }
            let inline = highlight_inline_owned(part, theme, style);
            spans.extend(inline);
            output.push(Line::from(spans));
        }
    }
}

fn split_html_br(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' && i + 4 <= bytes.len() {
            let tag = &line[i..i + 4];
            if tag == "<br>" {
                result.push(std::mem::take(&mut current));
                i += 4;
                continue;
            }
        }
        if bytes[i] == b'<' && i + 5 <= bytes.len() {
            let tag = &line[i..i + 5];
            if tag == "<br/>" {
                result.push(std::mem::take(&mut current));
                i += 5;
                continue;
            }
        }
        if let Some(ch) = line[i..].chars().next() {
            current.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    result.push(current);
    result
}

fn render_code_block(
    lines: &[String],
    lang: &str,
    theme: &ThemeConfig,
    width: usize,
    output: &mut Vec<Line<'static>>,
) {
    let border_style = Style::default().fg(theme.quote.resolve());
    let text_style = Style::default()
        .fg(theme.code.resolve())
        .bg(theme.code_bg.resolve());

    let lang_label = if lang.is_empty() || lang == "```" {
        String::new()
    } else {
        format!(" {} ", lang)
    };

    let top_border = if lang_label.is_empty() {
        format!("┌{}┐", "─".repeat(width.saturating_sub(2)))
    } else {
        let right_pad = width.saturating_sub(lang_label.len() + 3);
        format!("┌{}{}┐", lang_label, "─".repeat(right_pad))
    };
    output.push(Line::from(Span::styled(top_border, border_style)));

    for line in lines {
        let display_w: usize = line.chars().map(|c| c.width().unwrap_or(1) as usize).sum();
        let pad = width.saturating_sub(display_w + 3);
        let content = format!("│ {}{}│", line, " ".repeat(pad));
        output.push(Line::from(Span::styled(content, text_style)));
    }

    output.push(Line::from(Span::styled(
        format!("└{}┘", "─".repeat(width.saturating_sub(2))),
        border_style,
    )));
}

fn highlight_inline_owned(line: &str, theme: &ThemeConfig, base: Style) -> Vec<Span<'static>> {
    let bytes = line.as_bytes();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut i = 0usize;
    let mut start = 0usize;

    macro_rules! flush_plain {
        ($end:expr) => {
            if $end > start {
                spans.push(Span::styled(line[start..$end].to_string(), base));
            }
        };
    }

    while i < bytes.len() {
        if line[i..].starts_with("<!--") {
            if let Some(end) = line[i..].find("-->") {
                i += end + 3;
                start = i;
                continue;
            }
        }

        if line[i..].starts_with("**") {
            if let Some(end) = line[i + 2..].find("**") {
                flush_plain!(i);
                let text = line[i + 2..i + 2 + end].to_string();
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.bold.resolve())
                        .add_modifier(Modifier::BOLD),
                ));
                i += 2 + end + 2;
                start = i;
                continue;
            }
        }

        if line[i..].starts_with("~~") {
            if let Some(end) = line[i + 2..].find("~~") {
                flush_plain!(i);
                let text = line[i + 2..i + 2 + end].to_string();
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.italic.resolve())
                        .add_modifier(Modifier::DIM),
                ));
                i += 2 + end + 2;
                start = i;
                continue;
            }
        }

        if bytes[i] == b'[' {
            if let Some(bracket_end) = line[i + 1..].find(']') {
                let text_end = i + 1 + bracket_end;
                if bytes.get(text_end + 1) == Some(&b'(') {
                    if let Some(paren_len) = line[text_end + 2..].find(')') {
                        let paren_end = text_end + 2 + paren_len;
                        flush_plain!(i);
                        let link_text = line[i + 1..text_end].to_string();
                        spans.push(Span::styled(
                            link_text,
                            Style::default()
                                .fg(theme.link.resolve())
                                .add_modifier(Modifier::UNDERLINED),
                        ));
                        i = paren_end + 1;
                        start = i;
                        continue;
                    }
                }
            }
        }

        if bytes[i] == b'`' {
            if let Some(end) = line[i + 1..].find('`') {
                flush_plain!(i);
                let text = line[i + 1..i + 1 + end].to_string();
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.code.resolve())
                        .bg(theme.code_bg.resolve()),
                ));
                i += 1 + end + 1;
                start = i;
                continue;
            }
        }

        if (bytes[i] == b'*' || bytes[i] == b'_') && !line[i..].starts_with("**") {
            let marker = bytes[i] as char;
            if let Some(end) = line[i + 1..].find(marker) {
                flush_plain!(i);
                let text = line[i + 1..i + 1 + end].to_string();
                spans.push(Span::styled(
                    text,
                    Style::default()
                        .fg(theme.italic.resolve())
                        .add_modifier(Modifier::ITALIC),
                ));
                i += 1 + end + 1;
                start = i;
                continue;
            }
        }

        if bytes[i] == b'<' {
            let rest = &line[i..];

            if rest.starts_with("<u>") {
                if let Some(close) = rest[3..].find("</u>") {
                    flush_plain!(i);
                    let text = rest[3..3 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.italic.resolve())
                            .add_modifier(Modifier::UNDERLINED),
                    ));
                    i += 3 + close + 4;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<del>") {
                if let Some(close) = rest[5..].find("</del>") {
                    flush_plain!(i);
                    let text = rest[5..5 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.italic.resolve())
                            .add_modifier(Modifier::DIM),
                    ));
                    i += 5 + close + 6;
                    start = i;
                    continue;
                }
            }
            if rest.starts_with("<s>") {
                if let Some(close) = rest[3..].find("</s>") {
                    flush_plain!(i);
                    let text = rest[3..3 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.italic.resolve())
                            .add_modifier(Modifier::DIM),
                    ));
                    i += 3 + close + 4;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<mark>") {
                if let Some(close) = rest[6..].find("</mark>") {
                    flush_plain!(i);
                    let text = rest[6..6 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.mark_fg.resolve())
                            .bg(theme.mark_bg.resolve())
                            .add_modifier(Modifier::BOLD),
                    ));
                    i += 6 + close + 7;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<sub>") {
                if let Some(close) = rest[5..].find("</sub>") {
                    flush_plain!(i);
                    let text = rest[5..5 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default().fg(theme.italic.resolve()),
                    ));
                    i += 5 + close + 6;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<sup>") {
                if let Some(close) = rest[5..].find("</sup>") {
                    flush_plain!(i);
                    let text = rest[5..5 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default().fg(theme.italic.resolve()),
                    ));
                    i += 5 + close + 6;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<b>") {
                if let Some(close) = rest[3..].find("</b>") {
                    flush_plain!(i);
                    let text = rest[3..3 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.bold.resolve())
                            .add_modifier(Modifier::BOLD),
                    ));
                    i += 3 + close + 4;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<i>") {
                if let Some(close) = rest[3..].find("</i>") {
                    flush_plain!(i);
                    let text = rest[3..3 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.italic.resolve())
                            .add_modifier(Modifier::ITALIC),
                    ));
                    i += 3 + close + 4;
                    start = i;
                    continue;
                }
            }

            if rest.starts_with("<code>") {
                if let Some(close) = rest[6..].find("</code>") {
                    flush_plain!(i);
                    let text = rest[6..6 + close].to_string();
                    spans.push(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.code.resolve())
                            .bg(theme.code_bg.resolve()),
                    ));
                    i += 6 + close + 7;
                    start = i;
                    continue;
                }
            }
        }

        let step = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += step;
    }
    flush_plain!(line.len());
    if spans.is_empty() {
        spans.push(Span::styled(line.to_string(), base));
    }
    spans
}
