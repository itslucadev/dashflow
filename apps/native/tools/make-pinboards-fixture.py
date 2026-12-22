#!/usr/bin/env python3
"""Writes fixtures/pinboards.dashflow, the synthetic backup of pinboards.test.contract:

    python3 tools/make-pinboards-fixture.py

It is what a Mac with Dashflow Pro saves: the Default Pinboard "links" renamed to "Reading List" and red, a
Custom Pinboard "Invoices", and one clip from 2025 pinned to each. Pinned clips never expire."""
import base64
import json
import pathlib
import zipfile

BOARDS = [
    ("clipboard", "Clipboard", "blue"),
    ("links", "Reading List", "red"),
    ("notes", "Important Notes", "yellow"),
    ("emails", "Email Templates", "mint"),
    ("code", "Code Snippets", "purple"),
    ("board-1700000000000000000", "Invoices", "pink"),
]
CLIPS = [
    (1750000000, "DASHFLOW-E2E-INVOICE", "board-1700000000000000000"),
    (1750000060, "DASHFLOW-E2E-READING", "links"),
]


def clip(captured, text, board):
    data = base64.b64encode(text.encode()).decode()
    return {
        "captured": captured, "kind": "Text", "text": text, "preview": "", "source": "Notes", "icon": "",
        "title": text, "language": "", "pages": 0, "width": 0, "height": 0, "color": "",
        "bundle": "com.apple.Notes", "modified": captured * 1000,
        "items": [[{"uti": "public.utf8-plain-text", "data": data}]], "boards": [board],
    }


entries = {
    "manifest.json": {"format": "dashflow-backup", "version": 1, "app": "Dashflow 0.1.0", "createdAt": 1750000100, "counts": {"clips": len(CLIPS)}},
    "clipboard/boards.json": [{"id": id, "name": name, "color": color} for id, name, color in BOARDS],
}
target = pathlib.Path(__file__).parent.parent / "fixtures/pinboards.dashflow"
with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
    def put(name, text):
        # A fixed date, so the same content gives the same file.
        archive.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), text)

    for name, content in entries.items():
        put(name, json.dumps(content, indent=2) + "\n")
    put("clipboard/clips.jsonl", "".join(json.dumps(clip(*c)) + "\n" for c in CLIPS))
