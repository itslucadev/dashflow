"""Regenerate the character data from the pinned, unmodified Tinycast source."""
from pathlib import Path
native=Path(__file__).resolve().parents[1]
source=native.parents[1].parent/'tinycast/Tinycast/Features/Emoji/Model/EmojiData.generated.swift'
raw=source.read_text().split('static let raw = """',1)[1].split('"""',1)[0].strip()
(native/'data/assets/characters.txt').write_text(raw+'\n')
print(f'Ported {len(raw.splitlines())} original emoji/symbol records.')

from shutil import copyfile
keywords=source.parents[3]/'Resources/EmojiKeywords'
target=native/'data/assets/EmojiKeywords'
target.mkdir(exist_ok=True)
for pack in keywords.glob('*.txt'):
    copyfile(pack,target/pack.name)
