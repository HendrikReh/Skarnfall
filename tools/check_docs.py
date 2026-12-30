"""Check repository-local Markdown destinations and the assembled player site."""

from html.parser import HTMLParser
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
PAGES = ROOT / "pages"
# Mirrored by the Pages workflow.
SCREENSHOTS = {"tower-panel.png", "minefield.png", "barricade.png"}


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []
        self.ids = set()

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if key in {"href", "src"} and value:
                self.links.append(value)
            if key == "id":
                self.ids.add(value)


def main():
    pages = {}
    links = []
    errors = []
    for path in sorted(PAGES.glob("*.html")):
        parser = Links()
        parser.feed(path.read_text(encoding="utf-8"))
        pages[path] = parser.ids
        links.extend((path, url) for url in parser.links)

    for path in [*(ROOT / "docs").rglob("*.md"), *(ROOT.glob("*.md"))]:
        body = re.sub(r"```.*?```", "", path.read_text(encoding="utf-8"), flags=re.S)
        for url in re.findall(r"\]\(([^)]+)\)", body):
            links.append((path, url.strip("<>")))

    for path, url in links:
        ref = urlsplit(url)
        if ref.scheme or ref.netloc:
            continue
        target = (path.parent / unquote(ref.path)).resolve() if ref.path else path
        if target.parent == PAGES / "assets" and target.name in SCREENSHOTS:
            target = ROOT / "docs" / "screenshots" / target.name
        if not target.is_relative_to(ROOT) or not target.exists():
            errors.append(f"{path.relative_to(ROOT)} links to missing {url}")
        elif target in pages and ref.fragment and unquote(ref.fragment) not in pages[target]:
            errors.append(f"{path.relative_to(ROOT)} links to missing anchor {url}")

    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked {len(links)} references across documentation and {len(pages)} player pages.")


if __name__ == "__main__":
    main()
