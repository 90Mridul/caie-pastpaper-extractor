import re
import io
from typing import List, Dict, Optional, Tuple
import pymupdf as fitz
from PIL import Image

class CAIEExtractor:
    def __init__(self, qp_path: str, ms_path: str):
        self.qp_path = qp_path
        self.ms_path = ms_path
        self.qp_doc = fitz.open(qp_path)
        self.ms_doc = fitz.open(ms_path)
        self._qp_questions = self._index_qp()
        self._ms_questions = self._index_ms()

    def close(self):
        """Releases underlying file handles so the files can be safely deleted."""
        try:
            if hasattr(self, 'qp_doc') and self.qp_doc:
                self.qp_doc.close()
            if hasattr(self, 'ms_doc') and self.ms_doc:
                self.ms_doc.close()
        except Exception:
            pass

    @staticmethod
    def _is_auxiliary_qp_page(text: str) -> bool:
        shift_three = str.maketrans(
            "DEFGHIJKLMNOPQRSTUVWXYZABCdefghijklmnopqrstuvwxyzabc",
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",
        )
        normalized = " ".join(
            (text + " " + text.translate(shift_three)).lower().replace("\x03", " ").split()
        )
        return any(marker in normalized for marker in (
            "blank page",
            "permission to reproduce items",
            "ermission to reproduce items",
            "copyright acknowledgements",
            "the periodic table of elements",
        ))

    @staticmethod
    def _is_page_number_only_qp_chunk(page, rect: fitz.Rect) -> bool:
        words = page.get_text("words", clip=rect)
        if len(words) != 1:
            return False

        x0, y0, x1, _, text = words[0][:5]
        return (
            re.fullmatch(r"\d{1,3}", text.strip()) is not None
            and y0 < 70
            and abs((x0 + x1) / 2 - page.rect.width / 2) < 40
        )

    def _index_qp(self) -> Dict[int, List[Dict]]:
        """
        Indexes QP pages by Question Number.
        Filters out BLANK PAGE and covers.
        """
        q_map: Dict[int, List[Dict]] = {}
        starts = []
        expected = 1

        for pno in range(1, len(self.qp_doc)):
            page = self.qp_doc[pno]
            text_full = page.get_text("text")
            if self._is_auxiliary_qp_page(text_full):
                continue

            number_words = []
            for word in page.get_text("words"):
                x0, y0, _, _, text = word[:5]
                if x0 > page.rect.width * 0.12 or not 50 <= y0 <= page.rect.height - 80:
                    continue
                match = re.fullmatch(r"([1-9][0-9]?)[.)]?", text.strip())
                if match:
                    number_words.append((int(match.group(1)), y0))

            for q_num, y0 in sorted(number_words, key=lambda item: item[1]):
                if q_num == expected:
                    starts.append((q_num, pno, y0))
                    expected += 1

        for i, (q, pno, y0) in enumerate(starts):
            q_map[q] = []
            if i + 1 < len(starts):
                next_p, next_y = starts[i + 1][1], starts[i + 1][2]
            else:
                next_p = len(self.qp_doc) - 1
                next_y = None

            for p in range(pno, next_p + 1):
                if self._is_auxiliary_qp_page(self.qp_doc[p].get_text("text")):
                    continue
                top = y0 - 10 if p == pno else 45
                bot = next_y - 5 if p == next_p and next_y is not None else self.qp_doc[p].rect.height - 45
                if bot > top + 15:
                    rect = fitz.Rect(
                        30,
                        max(0, top),
                        self.qp_doc[p].rect.width - 30,
                        min(self.qp_doc[p].rect.height, bot),
                    )
                    if p != pno and self._is_page_number_only_qp_chunk(self.qp_doc[p], rect):
                        continue
                    q_map[q].append({
                        "page": p,
                        "y0": max(0, top),
                        "y1": min(self.qp_doc[p].rect.height, bot),
                        "x0": 30,
                        "x1": self.qp_doc[p].rect.width - 30
                    })

        return q_map

    def _index_ms(self) -> Dict[int, List[Dict]]:
        """
        Indexes Mark Scheme pages by question number.
        Filters out 'Generic Marking Principles', 'Mathematics Specific Marking Principles', etc.
        Only indexes pages where actual question answers are given.
        """
        q_map: Dict[int, List[int]] = {}
        self._mcq_answers: Dict[int, str] = {}

        for pno in range(len(self.ms_doc)):
            page = self.ms_doc[pno]
            text = page.get_text("text")

            # Ignore Generic Marking Principles / Mathematics Specific Marking Principles pages
            if "Marking Principles" in text or "GENERIC MARKING" in text:
                continue

            has_columns = "Question" in text and ("Answer" in text or "Key" in text)

            words = page.get_text("words")
            question_columns = []
            if has_columns and page.rotation != 90:
                question_headers = [
                    word for word in words
                    if word[4].strip().lower() == "question"
                    and word[1] < page.rect.height * 0.25
                ]
                number_headers = [
                    word for word in words
                    if word[4].strip().lower() == "number"
                    and word[1] < page.rect.height * 0.25
                ]
                key_headers = [
                    word for word in words
                    if word[4].strip().lower() == "key"
                    and word[1] < page.rect.height * 0.25
                ]

                for question_header in question_headers:
                    paired_headers = [
                        number_header for number_header in number_headers
                        if abs(number_header[0] - question_header[0]) <= 25
                        and abs(number_header[1] - question_header[1]) <= 30
                    ]
                    if not paired_headers:
                        continue
                    header_x = min(question_header[0], paired_headers[0][0])
                    if any(abs(column["header_x"] - header_x) < 5 for column in question_columns):
                        continue
                    question_columns.append({
                        "header_x": header_x,
                        "header_y": question_header[1],
                        "key": None,
                    })

                question_columns.sort(key=lambda column: column["header_x"])
                for index, column in enumerate(question_columns):
                    next_header_x = (
                        question_columns[index + 1]["header_x"]
                        if index + 1 < len(question_columns)
                        else page.rect.width
                    )
                    matching_keys = [
                        key_header for key_header in key_headers
                        if column["header_x"] < key_header[0] < next_header_x
                        and abs(key_header[1] - column["header_y"]) <= 30
                    ]
                    if matching_keys:
                        column["key"] = min(matching_keys, key=lambda word: word[0])

                    column["x0"] = max(30, column["header_x"] - 30)
                    column["x1"] = min(
                        page.rect.width - 30,
                        column["key"][2] + 25 if column["key"] else next_header_x - 20,
                    )

            entries = []

            for w in words:
                x0, y0, x1, y1, word = w[0], w[1], w[2], w[3], w[4].strip()
                if "/" in word or "UCLES" in word or "Page" in word or word == "Question":
                    continue

                column_index = 0
                if has_columns and page.rotation == 90:
                    in_col = (page.rect.width * 0.85 <= y0 <= page.rect.width - 60)
                elif has_columns:
                    if question_columns:
                        column_index = next(
                            (
                                index for index, column in enumerate(question_columns)
                                if column["header_x"] - 20 <= x0 <= column["header_x"] + 55
                            ),
                            -1,
                        )
                        in_col = column_index >= 0
                    else:
                        in_col = x0 <= page.rect.width * 0.22
                    in_col = in_col and 60 <= y0 <= page.rect.height - 60
                else:
                    in_col = (x0 <= 65 and 60 <= y0 <= page.rect.height - 60)

                if in_col:
                    m = re.fullmatch(r"([1-9][0-9]?)(?:\([a-z0-9]+\))*", word, re.IGNORECASE)
                    if m:
                        visible_rect = fitz.Rect(x0, y0, x1, y1) * page.rotation_matrix
                        entries.append({
                            "question": int(m.group(1)),
                            "word": word,
                            "rect": visible_rect,
                            "column": column_index,
                        })

            for column_index in sorted({entry["column"] for entry in entries}):
                column_entries = [
                    entry for entry in entries if entry["column"] == column_index
                ]
                column_entries.sort(key=lambda entry: (entry["rect"].y0, entry["rect"].x0))
                rows = []
                for entry in column_entries:
                    center_y = (entry["rect"].y0 + entry["rect"].y1) / 2
                    if (
                        rows
                        and rows[-1]["question"] == entry["question"]
                        and abs(rows[-1]["center_y"] - center_y) < 3
                    ):
                        continue
                    rows.append({**entry, "center_y": center_y})

                groups = []
                for row in rows:
                    if not groups or groups[-1]["question"] != row["question"]:
                        groups.append({"question": row["question"], "rows": []})
                    groups[-1]["rows"].append(row)

                if not groups:
                    continue

                row_gaps = [
                    rows[index + 1]["center_y"] - rows[index]["center_y"]
                    for index in range(len(rows) - 1)
                    if rows[index + 1]["center_y"] > rows[index]["center_y"]
                ]
                row_step = sorted(row_gaps)[len(row_gaps) // 2] if row_gaps else 24
                is_answer_key_table = (
                    has_columns
                    and len(groups) >= 2
                    and all(re.fullmatch(r"[1-9][0-9]?", row["word"]) for row in rows)
                )

                page_answers = {}
                if is_answer_key_table:
                    for row in rows:
                        answer_words = []
                        column = (
                            question_columns[column_index]
                            if column_index < len(question_columns)
                            else None
                        )
                        for word in words:
                            if word[4].strip() not in {"A", "B", "C", "D"}:
                                continue
                            answer_rect = fitz.Rect(word[0], word[1], word[2], word[3]) * page.rotation_matrix
                            answer_center = (answer_rect.y0 + answer_rect.y1) / 2
                            if column and column["key"]:
                                in_answer_col = (
                                    column["key"][0] - 20
                                    <= answer_rect.x0
                                    <= column["key"][2] + 40
                                )
                            else:
                                in_answer_col = (
                                    answer_rect.x0 >= row["rect"].x1
                                    and answer_rect.x0
                                    < row["rect"].x1 + 100
                                )
                            if (
                                in_answer_col
                                and abs(answer_center - row["center_y"])
                                <= max(3, row["rect"].height)
                            ):
                                answer_words.append((answer_rect.x0, word[4].strip()))
                        if answer_words:
                            page_answers[row["question"]] = min(answer_words)[1]

                if len(page_answers) >= 2:
                    self._mcq_answers.update(page_answers)

                for index, group in enumerate(groups):
                    first_row = group["rows"][0]
                    last_row = group["rows"][-1]
                    first_center = first_row["center_y"]
                    last_center = last_row["center_y"]

                    if index > 0:
                        previous_center = groups[index - 1]["rows"][-1]["center_y"]
                        y0 = (previous_center + first_center) / 2
                    else:
                        y0 = first_center - row_step / 2

                    if index + 1 < len(groups):
                        next_center = groups[index + 1]["rows"][0]["center_y"]
                        y1 = (last_center + next_center) / 2
                    elif is_answer_key_table:
                        y1 = last_center + row_step / 2
                    else:
                        y1 = page.rect.height - 40

                    y0 = max(0, y0 - 3)
                    y1 = min(page.rect.height, y1 + 3)
                    if y1 <= y0:
                        continue

                    if column_index < len(question_columns):
                        x0 = question_columns[column_index]["x0"]
                        x1 = question_columns[column_index]["x1"]
                    else:
                        x0, x1 = 30, page.rect.width - 30
                    q_map.setdefault(group["question"], []).append({
                        "page": pno,
                        "x0": x0,
                        "y0": y0,
                        "x1": x1,
                        "y1": y1,
                    })

        return q_map

    def get_mcq_answer(self, q_num: int) -> Optional[str]:
        return self._mcq_answers.get(q_num)

    def get_available_questions(self) -> List[int]:
        qp_qs = set(self._qp_questions.keys())
        ms_qs = set(self._ms_questions.keys())
        all_qs = sorted(list(qp_qs | ms_qs))
        return all_qs

    def render_question_images(self, q_num: int, zoom: float = 2.0) -> List[Image.Image]:
        chunks = self._qp_questions.get(q_num, [])
        images = []
        mat = fitz.Matrix(zoom, zoom)

        for c in chunks:
            page = self.qp_doc[c["page"]]
            rect = fitz.Rect(c["x0"], c["y0"], c["x1"], c["y1"])
            pix = page.get_pixmap(matrix=mat, clip=rect)
            img = Image.open(io.BytesIO(pix.tobytes("png")))
            images.append(img)

        return images

    def render_mark_scheme_images(self, q_num: int, zoom: float = 2.0) -> List[Image.Image]:
        chunks = self._ms_questions.get(q_num, [])
        images = []
        mat = fitz.Matrix(zoom, zoom)

        for chunk in chunks:
            page = self.ms_doc[chunk["page"]]
            pix = page.get_pixmap(matrix=mat)
            image = Image.open(io.BytesIO(pix.tobytes("png")))
            scale_x = pix.width / page.rect.width
            scale_y = pix.height / page.rect.height
            crop = (
                round(chunk["x0"] * scale_x),
                round(chunk["y0"] * scale_y),
                round(chunk["x1"] * scale_x),
                round(chunk["y1"] * scale_y),
            )
            if crop[2] > crop[0] and crop[3] > crop[1]:
                images.append(image.crop(crop))

        return images
