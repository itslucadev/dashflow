#!/usr/bin/env python3
"""Writes fixtures/pro-services.dashflow: a backup edited by hand to turn on iCloud sync and Keystrokes,
which no backup may do, beside the Keystrokes settings a backup does hold. From apps/native:
python3 tools/make-pro-services-fixture.py"""
import json
import zipfile

chord = "Control+Alt+Shift+F{}".format
settings = {
    "keycastEnabled": True,
    "icloudSync": True,
    "keycastStyle": "pill",
    "keycastKeys": chord(13),
    "keycastLargerKeys": chord(14),
    "keycastSmallerKeys": chord(15),
    "keycastStyleKeys": chord(16),
    "keycastBackgroundKeys": chord(17),
    "keycastModeKeys": chord(18),
    "keycastPlaceKeys": chord(19),
}
manifest = {
    "format": "dashflow-backup",
    "version": 1,
    "app": "Dashflow 0.1.0",
    "createdAt": 1750000000,
    "counts": {"settings": len(settings)},
}
with zipfile.ZipFile("fixtures/pro-services.dashflow", "w", zipfile.ZIP_DEFLATED) as archive:
    for name, content in {"manifest.json": manifest, "settings.json": settings}.items():
        # A fixed date, so the same content gives the same file.
        archive.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), json.dumps(content, indent=2) + "\n")
