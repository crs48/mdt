"""Check the example users take away from the landing page, without running MDT."""
import hashlib
import json
import re
import unittest
from pathlib import Path
from zipfile import ZipFile

SITE = Path(__file__).resolve().parents[1]
EXAMPLES = SITE / "public" / "examples"
POSTS = json.loads((SITE / "src/data/thread.json").read_text(encoding="utf-8"))


class TakeawayTest(unittest.TestCase):
    def test_downloads_match_viewer(self):
        with ZipFile(EXAMPLES / "manzanita.zip") as folder, ZipFile(
            EXAMPLES / "mdt-example-thread.zip"
        ) as originals:
            self.assertEqual(len(POSTS), 3)
            parent = None
            for post in POSTS:
                name = post["filename"]
                raw = (EXAMPLES / "thread" / name).read_bytes()
                self.assertEqual(raw, post["raw"].encode())
                self.assertEqual(raw, folder.read("Manzanita/Originals/" + name))
                self.assertEqual(raw, originals.read(name))
                # The portable export adds only the signature line to the hashed text.
                canonical = re.sub(rb'\A\+\+\+\nsignature = "[^"]+"\n', b"+++\n", raw)
                self.assertEqual(hashlib.sha256(canonical).hexdigest(), post["id"])
                self.assertEqual(name, post["id"] + ".mdt")
                self.assertEqual(post["replyTo"], parent)
                if parent:
                    self.assertIn(f'reply_to = "{parent}"', post["raw"])
                self.assertEqual(post["raw"].split("\n+++\n", 1)[1], post["body"])
                parent = post["id"]

    def test_offline_reading_copies(self):
        with ZipFile(EXAMPLES / "manzanita.zip") as folder:
            index = folder.read("Manzanita/Manzanita.md").decode()
            for n, post in enumerate(POSTS, start=1):
                name = f"{n:02}-{post['name'].split()[0]}.md"
                self.assertIn(f"]({name})", index)
                note = folder.read("Manzanita/" + name).decode()
                self.assertIn(post["id"], note)
                self.assertIn(post["body"], note)
                for link in re.findall(r"\]\(([^)]+)\)", note):
                    self.assertIn("Manzanita/" + link, folder.namelist())


if __name__ == "__main__":
    unittest.main()
