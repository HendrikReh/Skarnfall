# Building the engineering reference

Run `just reference` in the checkout with just, uv and Python 3.10 or newer. Open `target/reference/index.html` directly in a browser. The first build may download the two [pinned packages](../../tools/reference/requirements.txt). Once cached, run `UV_OFFLINE=1 just reference` to rebuild without network access. The game, player pages and ordinary `just validate` checks have no dependency on this toolchain.

## Find a section

Press `/` or focus the search field. Search combines words within one section and ranks heading matches first. Try `backup recovery` or `SKARN_SAVE`. Use the arrow keys to move through results, Enter to follow a link and Escape to clear the query. Every chapter is readable without scripts. Search runs locally. Links to the player guide, repository files on the main branch and upstream sources need network access and can lag local changes.

## Review a change

Edit the source Markdown. To add a chapter, review its contents and add its path and navigation label to `GROUPS` in the [builder](../../tools/build_reference.py). The site includes only these chapters and the named presentation files. Keep screenshots, raw recordings, credentials and local issue data out of the reference. The Markdown renderer escapes HTML, preserves fenced examples as code and rejects embedded images. Repository links expose their destinations, so review those paths too.

Run `just test-reference` and `just reference`. Review the rendered pages and the search data in `sections.js`. Check the changed headings on a narrow screen, follow a search result and check keyboard focus. Run `just check-reference` to compare the directory byte for byte with a fresh build. An unexpected file stops the build. Inspect it and move it outside the output directory before rebuilding. The metadata scan covers known patterns and cannot judge every disclosure.

The checks workflow builds a private rehearsal without an upload step. The player site has a separate deployment workflow. External publication requires review of the exact output and the owner’s approval.
