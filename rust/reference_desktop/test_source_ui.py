import shutil
import tempfile
import unittest
from pathlib import Path
from verify_source_ui import PINS, verify


class SourceUi(unittest.TestCase):
    def test_exact_and_two_negative_controls(self):
        origin = Path(__file__).resolve().parents[2]/'apps/crew_workspace'
        self.assertEqual(len(PINS),14)
        self.assertEqual(verify(origin),[])
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)
            for name in PINS: shutil.copyfile(origin/name,root/name)
            path=root/'shell.css'; data=path.read_bytes();path.write_bytes(bytes([data[0]^1])+data[1:]);(root/'roadmap.js').unlink()
            self.assertEqual(set(verify(root)),{'shell.css: digest mismatch','roadmap.js: missing or not a regular payload'})

if __name__=='__main__':unittest.main()
