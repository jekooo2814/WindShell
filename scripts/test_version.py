import unittest

from version import versions


class SeriesTests(unittest.TestCase):
    def test_patch_and_unrelated_manifest_edit(self):
        self.assertEqual(list(versions(["a", "b"], {"b": (0, 1, 0)})),
                         [("a", "0.1.1"), ("b", "0.1.2")])

    def test_new_series_and_stable(self):
        builds = versions("abcdef", {"b": (0, 2, 0), "d": (1, 1, 0), "f": (1, 2, 0)})
        self.assertEqual([version for _, version in builds],
                         ["0.1.1", "0.2.0", "0.2.1", "1.1.0", "1.1.1", "1.2.0"])

    def test_reject_manual_patch_skip_and_rollback(self):
        for invalid in [(0, 1, 1), (0, 3, 0), (1, 0, 0), (0, 0, 0)]:
            with self.assertRaises(ValueError):
                list(versions(["a"], {"a": invalid}))
