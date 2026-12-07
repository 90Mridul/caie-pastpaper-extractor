import unittest

import pymupdf

from downloader import source_urls_for_paper
from extractor import CAIEExtractor


class CAIEExtractorIndexTests(unittest.TestCase):
    def test_indexes_all_mcq_questions_from_standalone_number_words(self):
        qp_doc = pymupdf.open()
        cover = qp_doc.new_page()
        cover.insert_text((50, 50), "Multiple Choice")

        first_page = qp_doc.new_page()
        first_page.insert_text((50, 75), "1")
        first_page.insert_text((75, 75), "Question 1 body")
        first_page.insert_text((50, 780), "2")

        for first_question, question_count in ((2, 19), (21, 20)):
            page = qp_doc.new_page()
            for offset in range(question_count):
                question = first_question + offset
                y = 75 + offset * 34
                page.insert_text((50, y), str(question))
                page.insert_text((75, y), f"Question {question} body")
        copyright_page = qp_doc.new_page()
        copyright_page.insert_text((50, 75), "Permission to reproduce items")
        reference_page = qp_doc.new_page()
        reference_page.insert_text((50, 75), "The Periodic Table of Elements")

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.qp_doc = qp_doc

        try:
            question_map = extractor._index_qp()
            self.assertEqual(list(question_map), list(range(1, 41)))
            self.assertEqual(question_map[2][0]["page"], 2)
            self.assertEqual([chunk["page"] for chunk in question_map[40]], [3])
        finally:
            qp_doc.close()

    def test_indexes_nested_mark_scheme_headings_on_landscape_pages(self):
        ms_doc = pymupdf.open()
        page = ms_doc.new_page(width=842, height=595)
        page.insert_text((80, 45), "Question")
        page.insert_text((220, 45), "Answer")
        page.insert_text((80, 100), "1(a)(i)")
        page.insert_text((220, 100), "First answer")
        page.insert_text((80, 150), "2(b)(ii)")
        page.insert_text((220, 150), "Second answer")

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.ms_doc = ms_doc

        try:
            question_map = extractor._index_ms()
            self.assertEqual(
                [chunk["page"] for chunk in question_map[1]],
                [0],
            )
            self.assertEqual(
                [chunk["page"] for chunk in question_map[2]],
                [0],
            )
        finally:
            ms_doc.close()

    def test_indexes_both_columns_of_mcq_answer_key_tables(self):
        ms_doc = pymupdf.open()
        page = ms_doc.new_page()
        page.insert_text((148, 75), "Question")
        page.insert_text((150, 88), "Number")
        page.insert_text((231, 82), "Key")
        page.insert_text((346, 75), "Question")
        page.insert_text((349, 88), "Number")
        page.insert_text((430, 82), "Key")

        for offset, (left_answer, right_answer) in enumerate(
            (("B", "B"), ("C", "D"), ("D", "A"))
        ):
            y = 115 + offset * 30
            page.insert_text((167, y), str(offset + 1))
            page.insert_text((237, y), left_answer)
            page.insert_text((362, y), str(offset + 21))
            page.insert_text((435, y), right_answer)

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.ms_doc = ms_doc

        try:
            extractor._ms_questions = extractor._index_ms()
            self.assertEqual(
                set(extractor._ms_questions),
                {1, 2, 3, 21, 22, 23},
            )
            self.assertEqual(extractor.get_mcq_answer(3), "D")
            self.assertEqual(extractor.get_mcq_answer(23), "A")
            self.assertLess(extractor._ms_questions[3][0]["x1"], 300)
            self.assertGreater(extractor._ms_questions[23][0]["x0"], 300)
        finally:
            ms_doc.close()

    def test_extracts_and_crops_one_mcq_answer_row(self):
        ms_doc = pymupdf.open()
        page = ms_doc.new_page()
        page.insert_text((57, 75), "Question")
        page.insert_text((285, 75), "Answer")
        page.insert_text((505, 75), "Marks")

        for question, answer in enumerate(("A", "D", "C", "C"), start=1):
            y = 105 + (question - 1) * 30
            page.insert_text((78, y), str(question))
            page.insert_text((119, y), answer)
            page.insert_text((534, y), "1")

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.ms_doc = ms_doc

        try:
            extractor._ms_questions = extractor._index_ms()
            self.assertEqual(extractor.get_mcq_answer(4), "C")
            images = extractor.render_mark_scheme_images(4, zoom=1)
            self.assertEqual(len(images), 1)
            self.assertLess(images[0].height, 60)
            self.assertGreater(images[0].width, 500)
        finally:
            ms_doc.close()

    def test_omits_centered_page_number_from_question_continuation_crop(self):
        qp_doc = pymupdf.open()
        qp_doc.new_page()
        first_question_page = qp_doc.new_page()
        first_question_page.insert_text((50, 100), "1")
        first_question_page.insert_text((80, 120), "Question one")
        next_question_page = qp_doc.new_page()
        next_question_page.insert_text((297, 55), "3")
        next_question_page.insert_text((50, 100), "2")
        next_question_page.insert_text((80, 120), "Question two")

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.qp_doc = qp_doc

        try:
            question_map = extractor._index_qp()
            self.assertEqual([chunk["page"] for chunk in question_map[1]], [1])
        finally:
            qp_doc.close()

    def test_rotated_mark_scheme_ignores_numbers_outside_question_column(self):
        ms_doc = pymupdf.open()
        page = ms_doc.new_page(width=595, height=842)
        page.set_rotation(90)
        page.insert_text((80, 760), "Question")
        page.insert_text((180, 760), "Answer")
        page.insert_text((80, 735), "1(a)(i)")
        page.insert_text((130, 735), "2(a)(i)")
        page.insert_text((80, 667), "1")

        extractor = CAIEExtractor.__new__(CAIEExtractor)
        extractor.ms_doc = ms_doc

        try:
            question_map = extractor._index_ms()
            self.assertEqual(set(question_map), {1, 2})
        finally:
            ms_doc.close()

    def test_detects_font_encoded_copyright_appendix(self):
        self.assertTrue(
            CAIEExtractor._is_auxiliary_qp_page("3HUPLVVLRQ\x03 WR\x03 UHSURGXFH\x03 LWHPV")
        )

    def test_builds_fallback_urls_for_supported_mirrors(self):
        urls = source_urls_for_paper("9701_s23_ms_12.pdf", "9701", "2023", "s")
        pastpapers_url = (
            "https://pastpapers.co/caie/A-Level/Chemistry-9701/"
            "2023-May-June/9701_s23_ms_12.pdf"
        )
        bestexam_url = (
            "https://bestexamhelp.com/exam/cambridge-international-a-level/"
            "chemistry-9701/2023/9701_s23_ms_12.pdf"
        )
        xtremepape_url = (
            "https://papers.xtremepape.rs/CAIE/AS%20and%20A%20Level/"
            "Chemistry%20%289701%29/9701_s23_ms_12.pdf"
        )
        self.assertIn(pastpapers_url, urls)
        self.assertIn(bestexam_url, urls)
        self.assertIn(xtremepape_url, urls)
        self.assertLess(urls.index(bestexam_url), urls.index(xtremepape_url))
        self.assertLess(
            urls.index(xtremepape_url),
            next(index for index, url in enumerate(urls) if "dynamicpapers.com" in url),
        )

        computer_science_urls = source_urls_for_paper(
            "9618_w23_qp_12.pdf", "9618", "2023", "w"
        )
        self.assertIn(
            "https://bestexamhelp.com/exam/cambridge-international-a-level/"
            "computer-science-9618/2023/9618_w23_qp_12.pdf",
            computer_science_urls,
        )
        self.assertIn(
            "https://papers.xtremepape.rs/CAIE/AS%20and%20A%20Level/"
            "Computer%20Science%20%28for%20first%20examination%20in%202021%29"
            "%20%289618%29/9618_w23_qp_12.pdf",
            computer_science_urls,
        )
        custom_urls = source_urls_for_paper("1234_s23_ms_12.pdf", "1234", "2023", "s")
        self.assertFalse(any("pastpapers.co" in url for url in custom_urls))
        self.assertFalse(any("bestexamhelp.com" in url for url in custom_urls))
        self.assertFalse(any("xtremepape.rs" in url for url in custom_urls))
        economics_urls = source_urls_for_paper("9708_w23_ms_22.pdf", "9708", "2023", "w")
        self.assertIn(
            "https://pastpapers.co/caie/A-Level/Economics-9708/2023-Oct-Nov/9708_w23_ms_22.pdf",
            economics_urls,
        )


if __name__ == "__main__":
    unittest.main()
