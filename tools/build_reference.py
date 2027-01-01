"""Build the reviewed engineering reference without touching the player site."""
import argparse
from html import escape, unescape
import json
import os
from pathlib import Path
import re
from string import Template
import tempfile
from urllib.parse import quote, unquote, urlsplit

from markdown_it import MarkdownIt

from check_docs import Links, ROOT
from release import scan

# Navigation order also defines which documents may enter the search index.
GROUPS = {
    "Start here": {
        "docs/README.md": "Engineering guide",
        "CONTRIBUTING.md": "Contributing",
        "SECURITY.md": "Security and privacy",
    },
    "Architecture": {
        "docs/architecture/overview.md": "Game structure",
        "docs/architecture/simulation.md": "Simulation and combat",
        "docs/architecture/persistence.md": "Saving and recovery",
    },
    "Content": {
        "docs/content/authoring.md": "Editing game content",
        "docs/content/style.md": "Voice and terminology",
    },
    "Development": {
        "docs/development/testing.md": "Testing and profiling",
        "docs/development/baseline.md": "Combat baseline",
        "docs/development/replay.md": "Replay verification",
        "docs/development/coverage.md": "Properties and coverage",
        "docs/development/accessibility.md": "Accessibility and controls",
        "docs/development/reference.md": "Building the reference",
    },
    "Release": {
        "docs/operations/releases.md": "Mac releases",
        "docs/operations/notices.md": "Third-party notices",
    },
    "Decisions": {
        "docs/decisions/README.md": "Decision records",
        "docs/decisions/0001-simulation.md": "01 · Simulation clock",
        "docs/decisions/0002-content.md": "02 · Runtime content",
        "docs/decisions/0003-progress.md": "03 · Earned progress",
        "docs/decisions/0004-distribution.md": "04 · Distribution",
        "docs/decisions/0005-packages.md": "05 · Packages",
    },
}
PAGES = {path: Path(path).stem.lower() + ".html" for group in GROUPS.values() for path in group}
PAGES["docs/README.md"] = "index.html"
PAGES["docs/decisions/README.md"] = "decisions.html"
REPO = "https://github.com/HendrikReh/Skarnfall"
ASSETS = {"logo.svg": "pages/assets/logo.svg", "reference.css": "tools/reference/reference.css",
          "search.js": "tools/reference/search.js"}
TEMPLATE = "tools/reference/page.html"
MARKDOWN = MarkdownIt("commonmark", {"html": False}).enable("table")


def check_text(name, text):
    # Scan rendered entities and encoded link destinations as well as literal text.
    for value in (text, unquote(unescape(text))):
        scan(name, value.encode())
        if re.search(r"[\w.+-]+@[\w.-]+\.[a-zA-Z]{2,}|(?:^|[^\w])\.(?:beads|git|env|ssh)\b"
                     r"|[A-Z]:[\\/]Users[\\/]|file://|skarnfall-[a-z0-9]{3}(?:\.\d+)+\b"
                     r"|\b(?:github_pat_|gh[pousr]_)[a-z0-9_]{20,}", value, re.I):
            raise ValueError(f"{name} contains private metadata")


def read(root, name):
    path = root / name
    if path.resolve() != path or not path.is_file():
        raise ValueError(f"missing or linked input: {name}")
    text = path.read_text(encoding="utf-8")
    check_text(name, text)
    return text


def destination(root, source, href):
    ref = urlsplit(href)
    if ref.scheme == "https" and ref.hostname and not ref.username and not ref.password:
        return href
    path = unquote(ref.path)
    if ref.scheme or ref.netloc or ref.query or path.startswith("/") or "\\" in path:
        raise ValueError(f"unsupported link in {source}")
    if not path:
        return href
    target = Path(os.path.normpath((root / source).parent / path))
    relative = target.relative_to(root)
    if any(p.startswith(".") for p in relative.parts) or target.resolve(strict=True) != target:
        raise ValueError(f"unreviewed target in {source}")
    name = relative.as_posix()
    suffix = "#" + ref.fragment if ref.fragment else ""
    if name in PAGES:
        return PAGES[name] + suffix
    # Link to repository source without copying it into the site.
    if (name not in {"README.md", "LICENSE.md", "CHANGELOG.md", "docs/screenshots/menu.png"}
            and not name.startswith(("src/", "crates/", "tests/fixtures/", "tools/"))):
        raise ValueError(f"unreviewed target in {source}")
    kind = "tree" if target.is_dir() else "blob"
    return f"{REPO}/{kind}/main/{quote(name)}{suffix}"


def render(root, source):
    tokens = MARKDOWN.parse(read(root, source))
    if not tokens or tokens[0].tag != "h1":
        raise ValueError(f"missing title: {source}")
    sections = []
    for i, token in enumerate(tokens):
        if token.type == "heading_open":
            heading = tokens[i + 1].content
            anchor = re.sub(r"\s+", "-", re.sub(r"[^\w\s-]", "", heading.lower()).strip())
            if not anchor or (sections and token.tag == "h1"):
                raise ValueError(f"invalid heading: {source}")
            token.attrSet("id", anchor)
            sections.append({"heading": heading, "url": PAGES[source] + "#" + anchor, "text": []})
        elif token.type in {"fence", "code_block"}:
            sections[-1]["text"].append(token.content)
        elif token.type == "inline":
            for child in token.children:
                if child.type == "image":
                    raise ValueError(f"unreviewed image in {source}")
                if child.type == "link_open":
                    child.attrSet("href", destination(root, source, child.attrGet("href")))
                if child.type in {"text", "code_inline"}:
                    sections[-1]["text"].append(child.content)
        elif token.tag in {"th", "td"}:
            # The table extension otherwise emits inline styles.
            token.attrs.pop("style", None)
    for section in sections:
        section["title"] = sections[0]["heading"]
        section["text"] = " ".join(" ".join(section["text"]).split())
    return MARKDOWN.renderer.render(tokens, MARKDOWN.options, {}), sections


def navigation(current):
    links = []
    for group, items in GROUPS.items():
        links.append(f"<h2>{escape(group)}</h2>")
        for path, label in items.items():
            active = ' aria-current="page"' if path == current else ""
            links.append(f'<a href="{PAGES[path]}"{active}>{escape(label)}</a>')
    return "\n".join(links)


class PageLinks(Links):
    def handle_starttag(self, tag, attrs):
        if any(key == "id" and value in self.ids for key, value in attrs):
            raise ValueError("duplicate HTML id")
        super().handle_starttag(tag, attrs)


def validate(files, sections):
    pages = {}
    for name, text in files.items():
        check_text(name, text)
        if name.endswith(".html"):
            pages[name] = PageLinks()
            pages[name].feed(text)
    links = [(name, href) for name, page in pages.items() for href in page.links]
    links.extend(("search", section["url"]) for section in sections)
    for name, href in links:
        ref = urlsplit(href)
        if ref.scheme == "https" and ref.hostname:
            continue
        target = unquote(ref.path) or name
        if (ref.scheme or ref.netloc or target not in files
                or ref.fragment and (target not in pages or unquote(ref.fragment) not in pages[target].ids)):
            raise ValueError(f"broken reference link in {name}")
    return len(links)


def build(root):
    template = Template(read(root, TEMPLATE))
    files = {name: read(root, path) for name, path in ASSETS.items()}
    sections = []
    for group, items in GROUPS.items():
        for source in items:
            body, entries = render(root, source)
            toc = "".join(f'<a href="#{escape(s["url"].split("#")[1])}">{escape(s["heading"])}</a>'
                          for s in entries[1:])
            if toc:
                toc = "<h2>On this page</h2>" + toc
            filename = PAGES[source]
            if filename in files:
                raise ValueError(f"duplicate output: {filename}")
            files[filename] = template.substitute(
                title=escape(entries[0]["title"]), group=escape(group), article=body,
                menu=navigation(source), toc=toc, source=f"{REPO}/blob/main/{source}",
            )
            sections.extend(entries)
    files["sections.js"] = "const sections = " + json.dumps(sections, ensure_ascii=False) + ";\n"
    links = validate(files, sections)
    print(f"Selected inputs produced {len(PAGES)} pages, {len(sections)} sections and {links} links.")
    return files


def output(folder, files, *, check=False):
    if folder.resolve() != folder:
        raise ValueError("linked reference directory")
    if not check:
        folder.mkdir(parents=True, exist_ok=True)
    for path in folder.iterdir():
        if path.name not in files or path.is_symlink() or not path.is_file():
            raise ValueError("unexpected file in reference directory")
    for name, text in files.items():
        path = folder / name
        if not check:
            # Replace instead of following a pre-existing hard link.
            with tempfile.NamedTemporaryFile(dir=folder, delete=False) as tmp:
                tmp.write(text.encode())
            Path(tmp.name).chmod(0o644)
            Path(tmp.name).replace(path)
        if path.read_bytes() != text.encode():
            raise ValueError(f"stale reference output: {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare an existing build without writing")
    try:
        args = parser.parse_args()
        output(ROOT / "target/reference", build(ROOT), check=args.check)
        print("Verified target/reference/index.html and search data.")
    except (OSError, ValueError) as error:
        raise SystemExit(f"Reference check failed: {error}") from None
