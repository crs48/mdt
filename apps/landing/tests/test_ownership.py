"""Keep the offline example in sync with the interactive thread."""

import json
from pathlib import Path
import re
import unittest
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "public/examples"


class OwnershipExample(unittest.TestCase):
    def test_archive_matches_demo(self):
        posts = json.loads((ROOT / "src/data/thread.json").read_text(encoding="utf8"))
        names = {p["id"]: f"{i:02}-{p['name'].split()[0]}.md" for i, p in enumerate(posts, 1)}
        index = "Manzanita.md"
        notes = {index, *names.values()}
        originals = {f"Originals/{p['filename']}" for p in posts}
        with ZipFile(EXAMPLES / "manzanita.zip") as archive:
            self.assertCountEqual(archive.namelist(), [f"Manzanita/{f}" for f in notes | originals])
            content = {f: archive.read(f"Manzanita/{f}").decode() for f in notes}
            for name, text in content.items():
                for link in re.findall(r"\]\(([^)]+)\)", text):
                    self.assertIn(link, notes, f"Broken link in {name}")

            for post in posts:
                with self.subTest(post=post["id"]):
                    raw = archive.read(f"Manzanita/Originals/{post['filename']}")
                    self.assertEqual(raw, (EXAMPLES / "thread" / post["filename"]).read_bytes())
                    self.assertEqual(raw, post["raw"].encode())
                    note = content[names[post["id"]]]
                    self.assertIn(post["body"], note)
                    self.assertIn(post["id"], note)
                    self.assertIn(f"]({names[post['id']]})", content[index])
                    if post["replyTo"]:
                        self.assertIn(f"]({names[post['replyTo']]})", note)


if __name__ == "__main__":
    unittest.main()
