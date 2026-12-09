"""Tests of the parts that need no model: python3 -m unittest discover -s helpers/tts/tests"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))
from speak import aligned, listed, one_take, spoken, timed


class Speak(unittest.TestCase):
    def test_lines_are_recognised_by_their_marks(self):
        self.assertEqual(listed("> a\n> b"), ["a", "b"])
        self.assertIsNone(listed("> a\nb"))
        self.assertEqual(timed("@1.5 hi"), [(1.5, "hi")])

    def test_every_line_is_closed_before_the_next(self):
        self.assertEqual(one_take(["Why?", "Because", "好。"]), "Why? Because. 好。")

    def test_lines_are_found_in_one_take_despite_a_slip(self):
        heard = [("Gaji", 0.0, 0.4), ("luts", 0.4, 0.9), ("Catat", 1.5, 1.9), ("semua.", 1.9, 2.4)]
        found, matched = aligned(["Gaji ludes?", "Catat semua."], heard)
        self.assertGreater(matched, 0.85)
        (a, b, first), (c, d, _) = found
        self.assertEqual((a, c), (0.0, 1.5))
        self.assertTrue(b <= c and d == 2.4)
        self.assertEqual([share for _, share in first], [0.0, 4 / 9])

    def test_writing_without_spaces_lines_up_by_letter(self):
        found, matched = aligned(["今日は晴れ", "明日は雨"], [("今日", 0.0, 0.5), ("は晴れ", 0.5, 1.2), ("明日は雨", 1.6, 2.6)])
        self.assertEqual(matched, 1.0)
        self.assertEqual([round(t, 2) for t, _, _ in found], [0.0, 1.6])

    def test_stray_scraps_are_dropped_and_ends_faded(self):
        import numpy as np

        rate = 1000
        quiet = lambda ms: np.zeros(ms)
        tone = lambda ms: np.ones(ms)
        # a scrap, a gap, the words, a gap, another scrap cut off by the end of the file
        audio = np.concatenate([tone(80), quiet(300), tone(1000), quiet(60), tone(50)])
        cut = spoken(audio, rate, np)
        self.assertTrue(1000 <= len(cut) <= 1130, len(cut))
        self.assertEqual((cut[0], cut[-1]), (0.0, 0.0))
        self.assertEqual(cut.max(), 1.0)

    def test_a_line_nobody_said_is_not_guessed(self):
        self.assertIsNone(aligned(["hello", "xyz"], [("hello", 0.0, 1.0)]))


if __name__ == "__main__":
    unittest.main()
