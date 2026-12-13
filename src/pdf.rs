use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use image::ImageFormat;
use pdfium_render::prelude::{PdfRenderConfig, Pdfium};

use crate::archives::PaperPair;

const QUESTION_MAX: u8 = 99;
const RENDER_WIDTH: u32 = 1400;
type QuestionMap = BTreeMap<u8, Vec<Crop>>;
type AnswerMap = BTreeMap<u8, String>;

#[derive(Clone, Debug)]
pub struct Crop {
    pub page: i32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

fn text_y_bounds(page_height: f32, bottom: f32, top: f32, angle: f32) -> (f32, f32) {
    if angle.abs() < 1.0 || (angle - 180.0).abs() < 1.0 {
        (page_height - top, page_height - bottom)
    } else {
        (bottom, top)
    }
}

#[derive(Clone, Debug)]
pub struct PaperAnalysis {
    pub job_id: u64,
    pub paper_key: String,
    pub qp_path: std::path::PathBuf,
    pub ms_path: std::path::PathBuf,
    pub qp_source: String,
    pub ms_source: String,
    pub qp_questions: QuestionMap,
    pub ms_questions: QuestionMap,
    pub mcq_answers: AnswerMap,
    pub available_questions: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Word {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    paper_y0: f32,
    paper_y1: f32,
}

#[derive(Clone, Debug)]
struct QuestionColumn {
    header_x: f32,
    header_y: f32,
    key_x0: Option<f32>,
    key_x1: Option<f32>,
}

#[derive(Clone, Debug)]
struct MarkEntry {
    question: u8,
    word: Word,
    column: usize,
}

impl PaperAnalysis {
    pub fn from_pair(pdfium: &Pdfium, pair: PaperPair, job_id: u64) -> Result<Self, String> {
        let qp_questions = index_question_paper(pdfium, &pair.qp.path)?;
        let (mut ms_questions, mcq_answers) = index_mark_scheme(pdfium, &pair.ms.path)?;
        retain_matching_mark_scheme_questions(
            &qp_questions,
            &mut ms_questions,
            !mcq_answers.is_empty(),
        );
        let available_questions = qp_questions
            .keys()
            .chain(ms_questions.keys())
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();

        Ok(Self {
            job_id,
            paper_key: pair.key,
            qp_path: pair.qp.path,
            ms_path: pair.ms.path,
            qp_source: pair.qp.source,
            ms_source: pair.ms.source,
            qp_questions,
            ms_questions,
            mcq_answers,
            available_questions,
        })
    }

    pub fn crops(&self, document_type: &str, question: u8) -> Option<&[Crop]> {
        match document_type {
            "qp" => self.qp_questions.get(&question).map(Vec::as_slice),
            "ms" => self.ms_questions.get(&question).map(Vec::as_slice),
            _ => None,
        }
    }

    pub fn source_path(&self, document_type: &str) -> Option<&Path> {
        match document_type {
            "qp" => Some(&self.qp_path),
            "ms" => Some(&self.ms_path),
            _ => None,
        }
    }

    pub fn source_name(&self, document_type: &str) -> Option<&str> {
        match document_type {
            "qp" => Some(&self.qp_source),
            "ms" => Some(&self.ms_source),
            _ => None,
        }
    }
}

fn retain_matching_mark_scheme_questions(
    qp_questions: &QuestionMap,
    ms_questions: &mut QuestionMap,
    has_mcq_answers: bool,
) {
    if !has_mcq_answers && !qp_questions.is_empty() {
        ms_questions.retain(|question, _| qp_questions.contains_key(question));
    }
}

pub fn render_crop_png(pdfium: &Pdfium, path: &Path, crop: &Crop) -> Result<Vec<u8>, String> {
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|error| format!("Could not open source PDF: {error}"))?;
    let page = document
        .pages()
        .get(crop.page)
        .map_err(|error| format!("Could not open PDF page: {error}"))?;
    let page_width = page.width().value;
    if page_width <= 0.0 {
        return Err("PDF page has invalid dimensions.".to_owned());
    }
    let scale = RENDER_WIDTH as f32 / page_width;
    let x0 = (crop.x0 * scale).floor().max(0.0) as i32;
    let y0 = (crop.y0 * scale).floor().max(0.0) as i32;
    let x1 = (crop.x1 * scale).ceil().max((x0 + 1) as f32) as i32;
    let y1 = (crop.y1 * scale).ceil().max((y0 + 1) as f32) as i32;
    let config = PdfRenderConfig::new()
        .set_target_width(RENDER_WIDTH as i32)
        .set_maximum_height(2400)
        .limit_render_image_cache_size(true)
        .render_form_data(false);
    let bitmap = page
        .render_with_config(&config)
        .map_err(|error| format!("Could not render the PDF crop: {error}"))?;
    let image = bitmap
        .as_image()
        .map_err(|error| format!("Could not encode the PDF crop: {error}"))?;
    let x0 = (x0 as u32).min(image.width());
    let y0 = (y0 as u32).min(image.height());
    let x1 = (x1 as u32).min(image.width());
    let y1 = (y1 as u32).min(image.height());
    if x1 <= x0 || y1 <= y0 {
        return Err("The requested PDF crop is outside the rendered page.".to_owned());
    }
    let image = image.crop_imm(x0, y0, x1 - x0, y1 - y0);
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| format!("Could not encode the PNG: {error}"))?;
    Ok(output.into_inner())
}

fn index_question_paper(pdfium: &Pdfium, path: &Path) -> Result<QuestionMap, String> {
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|error| format!("Could not read the question paper: {error}"))?;
    let page_count = document.pages().len();
    let mut starts = Vec::new();

    for page_number in 1..page_count {
        let page = document
            .pages()
            .get(page_number)
            .map_err(|error| format!("Could not read question-paper page: {error}"))?;
        let width = page.width().value;
        let height = page.height().value;
        let (words, text) = extract_words(&page)?;
        if is_auxiliary_page(&text) {
            continue;
        }

        let mut candidates: Vec<_> = words
            .iter()
            .filter(|word| {
                word.x0 <= width * 0.16 && word.paper_y0 >= 30.0 && word.paper_y0 <= height - 80.0
            })
            .filter_map(|word| {
                parse_question_number(&word.text).map(|number| (number, word.paper_y0))
            })
            .collect();
        candidates.sort_by(|left, right| left.1.total_cmp(&right.1));

        for (number, y0) in candidates {
            if !starts.iter().any(|(question, _, _)| *question == number) {
                starts.push((number, page_number, y0));
            }
        }
    }

    let mut question_map = BTreeMap::new();
    for (index, (question, page_number, y0)) in starts.iter().copied().enumerate() {
        let (next_page, next_y) = starts
            .get(index + 1)
            .map(|(_, page, y)| (*page, Some(*y)))
            .unwrap_or((page_count.saturating_sub(1), None));
        let mut crops = Vec::new();

        for current_page in page_number..=next_page {
            let page = document
                .pages()
                .get(current_page)
                .map_err(|error| format!("Could not read question-paper page: {error}"))?;
            let width = page.width().value;
            let height = page.height().value;
            let (words, text) = extract_words(&page)?;
            if is_auxiliary_page(&text) {
                continue;
            }
            let top = if current_page == page_number {
                (y0 - 10.0).max(0.0)
            } else {
                45.0
            };
            let bottom = if current_page == next_page {
                next_y.map(|next| next - 5.0).unwrap_or(height - 45.0)
            } else {
                height - 45.0
            }
            .min(height);

            if bottom <= top + 15.0 {
                continue;
            }
            if current_page != page_number
                && is_page_number_only_chunk(&words, width, top, bottom, true)
            {
                continue;
            }
            crops.push(Crop {
                page: current_page,
                x0: 30.0,
                y0: top,
                x1: width - 30.0,
                y1: bottom,
            });
        }
        question_map.insert(question, crops);
    }
    Ok(question_map)
}

fn index_mark_scheme(pdfium: &Pdfium, path: &Path) -> Result<(QuestionMap, AnswerMap), String> {
    let question_map = index_mark_scheme_questions(pdfium, path)?;
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|error| format!("Could not read the mark scheme: {error}"))?;
    let mut mcq_answers = BTreeMap::new();

    for page_number in 0..document.pages().len() {
        let page = document
            .pages()
            .get(page_number)
            .map_err(|error| format!("Could not read mark-scheme page: {error}"))?;
        let width = page.width().value;
        let height = page.height().value;
        let (words, text) = extract_words(&page)?;
        if text.contains("Marking Principles") || text.contains("GENERIC MARKING") {
            continue;
        }
        let has_columns =
            text.contains("Question") && (text.contains("Answer") || text.contains("Key"));
        let columns = detect_question_columns(&words, has_columns, width, height);
        let entries = collect_mark_entries(&words, has_columns, width, height, &columns);

        for column_index in distinct_columns(&entries) {
            let rows = collect_rows(&entries, column_index);
            let groups = group_rows(&rows);
            if groups.is_empty() {
                continue;
            }
            let answer_key_table = has_columns
                && groups.len() >= 2
                && rows.iter().all(|row| is_plain_question_number(&row.text));

            if answer_key_table {
                let page_answers: Vec<_> = rows
                    .iter()
                    .filter_map(|row| {
                        find_mcq_answer(&words, row, column_index, &columns)
                            .map(|answer| (row.question, answer))
                    })
                    .collect();
                if page_answers.len() >= 2 {
                    mcq_answers.extend(page_answers);
                }
            }
        }
    }

    Ok((question_map, mcq_answers))
}

#[derive(Clone, Copy, Debug)]
struct MarkSchemeStart {
    question: u8,
    page: i32,
    y0: f32,
    structured: bool,
}

fn index_mark_scheme_questions(pdfium: &Pdfium, path: &Path) -> Result<QuestionMap, String> {
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|error| format!("Could not read the mark scheme: {error}"))?;
    let page_count = document.pages().len();
    let mut candidates = Vec::new();

    for page_number in 0..page_count {
        let page = document
            .pages()
            .get(page_number)
            .map_err(|error| format!("Could not read mark-scheme page: {error}"))?;
        let width = page.width().value;
        let height = page.height().value;
        let (words, text) = extract_words(&page)?;
        if text.contains("Marking Principles")
            || text.contains("GENERIC MARKING")
            || is_auxiliary_page(&text)
        {
            continue;
        }

        for word in words {
            if word.x0 > width * 0.16 || word.y0 < 50.0 || word.y0 > height - 80.0 {
                continue;
            }
            if let Some(question) = parse_question_heading(&word.text) {
                candidates.push(MarkSchemeStart {
                    question,
                    page: page_number,
                    y0: word.y0,
                    structured: parse_question_number(&word.text).is_none(),
                });
            } else if let Some(question) = parse_question_number(&word.text) {
                candidates.push(MarkSchemeStart {
                    question,
                    page: page_number,
                    y0: word.y0,
                    structured: false,
                });
            }
        }
    }

    let starts = select_mark_scheme_starts(&candidates);
    let mut question_map = BTreeMap::new();
    for (index, start) in starts.iter().copied().enumerate() {
        let (next_page, next_y) = starts
            .get(index + 1)
            .map(|next| (next.page, Some(next.y0)))
            .unwrap_or((page_count.saturating_sub(1), None));
        let mut crops = Vec::new();

        for current_page in start.page..=next_page {
            let page = document
                .pages()
                .get(current_page)
                .map_err(|error| format!("Could not read mark-scheme page: {error}"))?;
            let width = page.width().value;
            let height = page.height().value;
            let (words, text) = extract_words(&page)?;
            if text.contains("Marking Principles")
                || text.contains("GENERIC MARKING")
                || is_auxiliary_page(&text)
            {
                continue;
            }
            let top = if current_page == start.page {
                (start.y0 - 10.0).max(0.0)
            } else {
                45.0
            };
            let bottom = if current_page == next_page {
                next_y.map(|next| next - 5.0).unwrap_or(height - 45.0)
            } else {
                height - 45.0
            }
            .min(height);

            if bottom <= top + 15.0 {
                continue;
            }
            if current_page != start.page
                && (is_page_number_only_chunk(&words, width, top, bottom, false)
                    || is_mark_scheme_header_only_chunk(&words, width, top, bottom))
            {
                continue;
            }
            crops.push(Crop {
                page: current_page,
                x0: 30.0,
                y0: top,
                x1: width - 30.0,
                y1: bottom,
            });
        }
        question_map.insert(start.question, crops);
    }
    Ok(question_map)
}

fn select_mark_scheme_starts(candidates: &[MarkSchemeStart]) -> Vec<MarkSchemeStart> {
    if candidates.iter().any(|candidate| candidate.structured) {
        let mut starts: Vec<MarkSchemeStart> = Vec::new();
        for candidate in candidates {
            if let Some(existing) = starts
                .iter_mut()
                .find(|start| start.question == candidate.question)
            {
                if !existing.structured && candidate.structured {
                    *existing = *candidate;
                }
            } else {
                starts.push(*candidate);
            }
        }
        starts.sort_by(|left, right| {
            left.page
                .cmp(&right.page)
                .then_with(|| left.y0.total_cmp(&right.y0))
        });
        return starts;
    }

    let mut starts = Vec::new();
    let mut expected = 1u8;

    loop {
        let Some(start) = candidates
            .iter()
            .find(|candidate| candidate.question == expected && candidate.structured)
            .or_else(|| {
                candidates
                    .iter()
                    .find(|candidate| candidate.question == expected)
            })
            .copied()
        else {
            break;
        };
        starts.push(start);
        if expected == QUESTION_MAX {
            break;
        }
        expected += 1;
    }
    starts
}

#[derive(Clone, Debug)]
struct MarkRow {
    question: u8,
    text: String,
    center_y: f32,
    height: f32,
    x1: f32,
}

fn detect_question_columns(
    words: &[Word],
    has_columns: bool,
    page_width: f32,
    page_height: f32,
) -> Vec<QuestionColumn> {
    if !has_columns {
        return Vec::new();
    }
    let question_headers: Vec<_> = words
        .iter()
        .filter(|word| word.text.eq_ignore_ascii_case("question") && word.y0 < page_height * 0.25)
        .collect();
    let number_headers: Vec<_> = words
        .iter()
        .filter(|word| word.text.eq_ignore_ascii_case("number") && word.y0 < page_height * 0.25)
        .collect();
    let key_headers: Vec<_> = words
        .iter()
        .filter(|word| word.text.eq_ignore_ascii_case("key") && word.y0 < page_height * 0.25)
        .collect();
    let mut columns = Vec::<QuestionColumn>::new();

    for question in question_headers {
        let Some(number) = number_headers.iter().find(|number| {
            (number.x0 - question.x0).abs() <= 25.0 && (number.y0 - question.y0).abs() <= 30.0
        }) else {
            continue;
        };
        let header_x = question.x0.min(number.x0);
        if columns
            .iter()
            .any(|column| (column.header_x - header_x).abs() < 5.0)
        {
            continue;
        }
        columns.push(QuestionColumn {
            header_x,
            header_y: question.y0,
            key_x0: None,
            key_x1: None,
        });
    }
    columns.sort_by(|left, right| left.header_x.total_cmp(&right.header_x));

    for index in 0..columns.len() {
        let next_header_x = columns
            .get(index + 1)
            .map(|column| column.header_x)
            .unwrap_or(page_width);
        if let Some(key) = key_headers
            .iter()
            .filter(|key| {
                key.x0 > columns[index].header_x
                    && key.x0 < next_header_x
                    && (key.y0 - columns[index].header_y).abs() <= 30.0
            })
            .min_by(|left, right| left.x0.total_cmp(&right.x0))
        {
            columns[index].key_x0 = Some(key.x0);
            columns[index].key_x1 = Some(key.x1);
        }
    }
    columns
}

fn collect_mark_entries(
    words: &[Word],
    has_columns: bool,
    page_width: f32,
    page_height: f32,
    columns: &[QuestionColumn],
) -> Vec<MarkEntry> {
    words
        .iter()
        .filter(|word| {
            !word.text.contains('/')
                && !word.text.contains("UCLES")
                && !word.text.eq_ignore_ascii_case("page")
                && !word.text.eq_ignore_ascii_case("question")
        })
        .filter_map(|word| {
            let column = if has_columns && !columns.is_empty() {
                columns.iter().position(|column| {
                    word.x0 >= column.header_x - 20.0 && word.x0 <= column.header_x + 55.0
                })?
            } else {
                let max_question_x = if has_columns {
                    page_width * 0.35
                } else {
                    110.0_f32.min(page_width * 0.22)
                };
                if word.x0 < 40.0 || word.x0 > max_question_x {
                    return None;
                }
                if !has_columns && is_plain_question_number(&word.text) && word.x0 > 65.0 {
                    return None;
                }
                0
            };
            if word.y0 < 60.0 || word.y0 > page_height - 60.0 {
                return None;
            }
            Some(MarkEntry {
                question: parse_question_heading(&word.text)?,
                word: word.clone(),
                column,
            })
        })
        .collect()
}

fn distinct_columns(entries: &[MarkEntry]) -> Vec<usize> {
    let mut columns: Vec<_> = entries.iter().map(|entry| entry.column).collect();
    columns.sort_unstable();
    columns.dedup();
    columns
}

fn collect_rows(entries: &[MarkEntry], column_index: usize) -> Vec<MarkRow> {
    let mut column_entries: Vec<_> = entries
        .iter()
        .filter(|entry| entry.column == column_index)
        .collect();
    column_entries.sort_by(|left, right| {
        left.word
            .y0
            .total_cmp(&right.word.y0)
            .then_with(|| left.word.x0.total_cmp(&right.word.x0))
    });

    let mut rows: Vec<MarkRow> = Vec::new();
    for entry in column_entries {
        let center_y = (entry.word.y0 + entry.word.y1) / 2.0;
        if rows.last().is_some_and(|last| {
            last.question == entry.question && (last.center_y - center_y).abs() < 3.0
        }) {
            continue;
        }
        rows.push(MarkRow {
            question: entry.question,
            text: entry.word.text.clone(),
            center_y,
            height: entry.word.y1 - entry.word.y0,
            x1: entry.word.x1,
        });
    }
    rows
}

fn group_rows(rows: &[MarkRow]) -> Vec<Vec<MarkRow>> {
    let mut groups: Vec<Vec<MarkRow>> = Vec::new();
    for row in rows {
        if groups
            .last()
            .is_none_or(|group| group[0].question != row.question)
        {
            groups.push(Vec::new());
        }
        groups.last_mut().expect("a group exists").push(row.clone());
    }
    groups
}

fn find_mcq_answer(
    words: &[Word],
    row: &MarkRow,
    column_index: usize,
    columns: &[QuestionColumn],
) -> Option<String> {
    let column = columns.get(column_index);
    words
        .iter()
        .filter(|word| matches!(word.text.as_str(), "A" | "B" | "C" | "D"))
        .filter(|word| {
            let center_y = (word.y0 + word.y1) / 2.0;
            (center_y - row.center_y).abs() <= 4.0_f32.max(row.height)
        })
        .filter(|word| {
            if let Some(column) = column
                && let (Some(key_x0), Some(key_x1)) = (column.key_x0, column.key_x1)
            {
                return word.x0 >= key_x0 - 20.0 && word.x0 <= key_x1 + 40.0;
            }
            word.x0 >= row.x1 && word.x0 < row.x1 + 100.0
        })
        .min_by(|left, right| left.x0.total_cmp(&right.x0))
        .map(|word| word.text.clone())
}

fn is_plain_question_number(text: &str) -> bool {
    parse_question_number(text).is_some()
}

fn parse_question_number(text: &str) -> Option<u8> {
    let token = text.trim().trim_end_matches(['.', ')']);
    let number = token.parse::<u8>().ok()?;
    (1..=QUESTION_MAX).contains(&number).then_some(number)
}

fn parse_question_heading(text: &str) -> Option<u8> {
    let first = text.chars().next()?;
    if !first.is_ascii_digit() || first == '0' {
        return None;
    }
    let number_text: String = text.chars().take_while(char::is_ascii_digit).collect();
    let number = number_text.parse::<u8>().ok()?;
    if !(1..=QUESTION_MAX).contains(&number) {
        return None;
    }
    let mut suffix = &text[number_text.len()..];
    while !suffix.is_empty() {
        let part = suffix.strip_prefix('(')?;
        let closing = part.find(')')?;
        let label = &part[..closing];
        if label.is_empty() || !label.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return None;
        }
        suffix = &part[closing + 1..];
    }
    Some(number)
}

fn is_auxiliary_page(text: &str) -> bool {
    let lower = text.to_lowercase();
    let decoded = shift_three_to_plain(text).to_lowercase();
    let combined = format!("{lower} {decoded}")
        .replace('\u{3}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    [
        "blank page",
        "permission to reproduce items",
        "ermission to reproduce items",
        "copyright acknowledgements",
        "the periodic table of elements",
    ]
    .iter()
    .any(|marker| combined.contains(marker))
}

fn shift_three_to_plain(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            'A'..='C' => char::from_u32(character as u32 + 23).unwrap_or(character),
            'D'..='Z' => char::from_u32(character as u32 - 3).unwrap_or(character),
            'a'..='c' => char::from_u32(character as u32 + 23).unwrap_or(character),
            'd'..='z' => char::from_u32(character as u32 - 3).unwrap_or(character),
            _ => character,
        })
        .collect()
}

fn is_page_number_only_chunk(
    words: &[Word],
    page_width: f32,
    top: f32,
    bottom: f32,
    paper_coordinates: bool,
) -> bool {
    let chunk_words: Vec<_> = words
        .iter()
        .filter(|word| {
            let (y0, y1) = if paper_coordinates {
                (word.paper_y0, word.paper_y1)
            } else {
                (word.y0, word.y1)
            };
            y0 >= top && y1 <= bottom
        })
        .collect();
    if chunk_words.len() != 1 {
        return false;
    }

    let word = chunk_words[0];
    let (y0, _) = if paper_coordinates {
        (word.paper_y0, word.paper_y1)
    } else {
        (word.y0, word.y1)
    };
    parse_question_number(&word.text).is_some()
        && y0 < 70.0
        && ((word.x0 + word.x1) / 2.0 - page_width / 2.0).abs() < 40.0
}

fn is_mark_scheme_header_only_chunk(
    words: &[Word],
    page_width: f32,
    top: f32,
    bottom: f32,
) -> bool {
    let chunk_words: Vec<_> = words
        .iter()
        .filter(|word| word.y0 >= top && word.y1 <= bottom)
        .collect();
    if chunk_words.is_empty() {
        return false;
    }
    chunk_words.iter().all(|word| {
        is_mark_scheme_header_word(&word.text)
            || (parse_question_number(&word.text).is_some()
                && ((word.x0 + word.x1) / 2.0 - page_width / 2.0).abs() < 40.0)
    })
}

fn is_mark_scheme_header_word(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "question"
            | "answer"
            | "marks"
            | "mark"
            | "scheme"
            | "page"
            | "may/june"
            | "cambridge"
            | "university"
            | "press"
            | "published"
            | "©"
            | "as"
            | "&"
            | "a"
            | "level"
    ) {
        return true;
    }
    let parts: Vec<_> = lower.split('/').collect();
    parts.len() == 2
        && parts[0].len() == 4
        && parts[0].bytes().all(|byte| byte.is_ascii_digit())
        && parts[1].len() == 2
        && parts[1].bytes().all(|byte| byte.is_ascii_digit())
}

fn extract_words(page: &pdfium_render::prelude::PdfPage) -> Result<(Vec<Word>, String), String> {
    let page_height = page.height().value;
    let text = page
        .text()
        .map_err(|error| format!("Could not read page text: {error}"))?;
    let characters = text.chars();
    let mut full_text = String::new();
    let mut words = Vec::new();
    let mut current = WordBuilder::default();

    for character in characters.iter() {
        let Some(glyph) = character.unicode_char() else {
            continue;
        };
        full_text.push(glyph);
        if glyph.is_whitespace() {
            current.flush(&mut words);
            continue;
        }
        let bounds = character
            .loose_bounds()
            .or_else(|_| character.tight_bounds())
            .map_err(|error| format!("Could not read text coordinates: {error}"))?;
        let x0 = bounds.left().value;
        let x1 = bounds.right().value;
        let angle = character
            .angle_degrees()
            .map_err(|error| format!("Could not read text rotation: {error}"))?;
        let (y0, y1) = text_y_bounds(
            page_height,
            bounds.bottom().value,
            bounds.top().value,
            angle,
        );
        let paper_y0 = page_height - bounds.top().value;
        let paper_y1 = page_height - bounds.bottom().value;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        current.push(glyph, x0, y0, x1, y1, paper_y0, paper_y1);
    }
    current.flush(&mut words);
    words.sort_by(|left, right| {
        left.y0
            .total_cmp(&right.y0)
            .then_with(|| left.x0.total_cmp(&right.x0))
    });
    Ok((words, full_text))
}

#[derive(Default)]
struct WordBuilder {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    paper_y0: f32,
    paper_y1: f32,
}

impl WordBuilder {
    fn push(
        &mut self,
        character: char,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        paper_y0: f32,
        paper_y1: f32,
    ) {
        if self.text.is_empty() {
            self.x0 = x0;
            self.y0 = y0;
            self.x1 = x1;
            self.y1 = y1;
            self.paper_y0 = paper_y0;
            self.paper_y1 = paper_y1;
        } else {
            self.x0 = self.x0.min(x0);
            self.y0 = self.y0.min(y0);
            self.x1 = self.x1.max(x1);
            self.y1 = self.y1.max(y1);
            self.paper_y0 = self.paper_y0.min(paper_y0);
            self.paper_y1 = self.paper_y1.max(paper_y1);
        }
        self.text.push(character);
    }

    fn flush(&mut self, words: &mut Vec<Word>) {
        if !self.text.is_empty() {
            words.push(Word {
                text: std::mem::take(&mut self.text),
                x0: self.x0,
                y0: self.y0,
                x1: self.x1,
                y1: self.y1,
                paper_y0: self.paper_y0,
                paper_y1: self.paper_y1,
            });
            self.x0 = 0.0;
            self.y0 = 0.0;
            self.x1 = 0.0;
            self.y1 = 0.0;
            self.paper_y0 = 0.0;
            self.paper_y1 = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_question_heading_tokens() {
        assert_eq!(parse_question_number("12."), Some(12));
        assert_eq!(parse_question_heading("1"), Some(1));
        assert_eq!(parse_question_heading("3(a)(ii)"), Some(3));
        assert_eq!(parse_question_heading("3(a)(ii)."), None);
        assert_eq!(parse_question_heading("3rd"), None);
        assert_eq!(parse_question_heading("3()"), None);
        assert_eq!(parse_question_number("0"), None);
        assert_eq!(parse_question_number("100"), None);
    }

    #[test]
    fn converts_rotated_text_coordinates_for_pdf_rendering() {
        assert_eq!(text_y_bounds(595.0, 83.0, 89.0, 270.0), (83.0, 89.0));
        assert_eq!(text_y_bounds(842.0, 757.0, 767.0, 0.0), (75.0, 85.0));
    }

    #[test]
    fn detects_caie_auxiliary_pages_and_encoded_text() {
        assert!(is_auxiliary_page("This is a blank page"));
        assert!(is_auxiliary_page(
            "3HUPLVVLRQ\x03 WR\x03 UHSURGXFH\x03 LWHPV"
        ));
        assert!(!is_auxiliary_page("Question 3. Explain the result."));
    }

    #[test]
    fn skips_centered_page_number_continuation_chunks() {
        let words = vec![Word {
            text: "3".to_owned(),
            x0: 416.0,
            y0: 50.0,
            x1: 425.0,
            y1: 66.0,
            paper_y0: 50.0,
            paper_y1: 66.0,
        }];
        assert!(is_page_number_only_chunk(&words, 842.0, 45.0, 82.0, false));
    }

    #[test]
    fn skips_mark_scheme_header_only_continuation_chunks() {
        let words = vec![
            Word {
                text: "Question".to_owned(),
                x0: 50.0,
                y0: 50.0,
                x1: 100.0,
                y1: 65.0,
                paper_y0: 50.0,
                paper_y1: 65.0,
            },
            Word {
                text: "Answer".to_owned(),
                x0: 200.0,
                y0: 50.0,
                x1: 250.0,
                y1: 65.0,
                paper_y0: 50.0,
                paper_y1: 65.0,
            },
            Word {
                text: "Marks".to_owned(),
                x0: 500.0,
                y0: 50.0,
                x1: 550.0,
                y1: 65.0,
                paper_y0: 50.0,
                paper_y1: 65.0,
            },
        ];
        assert!(is_mark_scheme_header_only_chunk(&words, 842.0, 45.0, 70.0));

        let meaningful = vec![Word {
            text: "2(a)".to_owned(),
            x0: 50.0,
            y0: 50.0,
            x1: 90.0,
            y1: 65.0,
            paper_y0: 50.0,
            paper_y1: 65.0,
        }];
        assert!(!is_mark_scheme_header_only_chunk(
            &meaningful,
            842.0,
            45.0,
            70.0
        ));
    }

    #[test]
    fn limits_structured_mark_scheme_questions_to_the_question_paper() {
        let mut qp = BTreeMap::new();
        qp.insert(1, vec![]);
        qp.insert(2, vec![]);
        let mut ms = BTreeMap::new();
        ms.insert(1, vec![]);
        ms.insert(2, vec![]);
        ms.insert(60, vec![]);
        retain_matching_mark_scheme_questions(&qp, &mut ms, false);
        assert_eq!(ms.keys().copied().collect::<Vec<_>>(), vec![1, 2]);

        ms.insert(60, vec![]);
        retain_matching_mark_scheme_questions(&qp, &mut ms, true);
        assert!(ms.contains_key(&60));
    }

    #[test]
    fn prefers_structured_mark_scheme_headings_and_uses_the_next_question() {
        let candidates = vec![
            MarkSchemeStart {
                question: 1,
                page: 0,
                y0: 80.0,
                structured: false,
            },
            MarkSchemeStart {
                question: 1,
                page: 0,
                y0: 150.0,
                structured: true,
            },
            MarkSchemeStart {
                question: 1,
                page: 0,
                y0: 220.0,
                structured: true,
            },
            MarkSchemeStart {
                question: 2,
                page: 1,
                y0: 90.0,
                structured: true,
            },
        ];

        let starts = select_mark_scheme_starts(&candidates);
        assert_eq!(starts.len(), 2);
        assert_eq!(starts[0].question, 1);
        assert_eq!(starts[0].page, 0);
        assert_eq!(starts[0].y0, 150.0);
        assert_eq!(starts[1].question, 2);
        assert_eq!(starts[1].page, 1);
    }
}
