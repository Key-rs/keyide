#!/usr/bin/env python3
"""Find likely user-visible placeholder text, starting from workspace production sources.

Run `python tools/settings_placeholder_scan.py` from any working directory. Scans
Rust string literal lines in workspace src trees and bundled i18n .properties
values. Ignores Rust comments, attributes, conventional test files/directories,
and simple test-only items. Reviewed non-placeholders stay visible in the
report; any new candidate needs review and exits nonzero. This is
not a rendering test: text assembled at runtime, escaped/split across literals,
loaded externally, or phrased without a listed marker can be missed.
"""

import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SOURCE_ROOTS = (
    "app/src", "foundation/*/src", "platform/src", "ui/*/src",
    "language-packs/*/src", "plugins/*/src", "products/*/src",
)
MARKER = re.compile(
    r"待抄|占位|未接入|未实现|待实现|敬请期待|功能预留"
    r"|\b(?:coming soon|not (?:yet )?implemented|implementation pending|"
    r"(?:this is a|only a) placeholder|placeholder (?:page|feature|panel|action)s?)\b",
    re.IGNORECASE,
)
TOKEN = re.compile(
    r"(?P<line>//[^\n]*)|(?P<block>/\*)"
    r"|(?P<raw>(?<!\w)(?:br|cr|r)(?P<hashes>\#*)\"(?P<raw_text>.*?)\"(?P=hashes))"
    r'|(?P<string>"(?P<text>(?:[^"\\]|\\.)*)")'
    r"|(?P<char>'(?:[^'\\\n]|\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|.))')"
    r"|(?P<punct>[#\[\]{}();!])",
    re.DOTALL,
)
BLOCK = re.compile(r"/\*|\*/")
TEST_ATTRIBUTE = re.compile(r"\s*(?:cfg\s*\(\s*test\s*\)|(?:gpui_kit::)?test)\s*")
CLOSE = {"(": ")", "[": "]", "{": "}"}

REVIEWED = {
    ("app/src/app.rs", "产品占位工具窗注册失败: {error}"): "startup log",
    ("platform/src/contracts/remote.rs", "远程开发传输尚未实现: {message}"):
        "unsupported transport error, not a settings control",
    ("ui/core/src/actions/keymap.rs", "键位 {} 指向未实现的动作 {}"):
        "reports a real rejected shortcut binding",
    ("platform/i18n/base/messages/IdeBundle.properties",
     "Hide classes where the method is not implemented legally"): "implementation search filter",
}


def rust_tokens(source):
    pos = 0
    while (token := TOKEN.search(source, pos)) is not None:
        pos = token.end()
        if token.lastgroup == "block":
            depth = 1
            while depth and (delimiter := BLOCK.search(source, pos)) is not None:
                pos = delimiter.end()
                depth += 1 if delimiter[0] == "/*" else -1
            if depth:
                break
        elif token.lastgroup not in ("line", "char"):
            yield token


def skip_balanced(tokens, first):
    stack = [CLOSE[first]]
    for token in tokens:
        if token[0] == stack[-1]:
            stack.pop()
            if not stack:
                return token
        elif token[0] in CLOSE:
            stack.append(CLOSE[token[0]])
    return None


def skip_test_item(tokens):
    for token in tokens:
        value = token[0]
        if value == ";":
            return
        if value in CLOSE:
            skip_balanced(tokens, value)
            if value == "{":
                return


def rust_literals(source):
    tokens = rust_tokens(source)
    line = 1
    pos = 0
    for token in tokens:
        if token[0] == "#":
            bracket = next(tokens, None)
            inner = bracket is not None and bracket[0] == "!"
            if inner:
                bracket = next(tokens, None)
            if bracket is not None and bracket[0] == "[":
                end = skip_balanced(tokens, "[")
                if end is not None and TEST_ATTRIBUTE.fullmatch(source[bracket.end():end.start()]):
                    if inner:
                        return
                    skip_test_item(tokens)
            continue
        if token.lastgroup not in ("raw", "string"):
            continue
        content = "raw_text" if token.lastgroup == "raw" else "text"
        start = token.start(content)
        line += source.count("\n", pos, start)
        pos = start
        yield line, token[content]


def property_values(source):
    # Production IDEA bundles use UTF-8 `key=value`; comments and keys are not UI text.
    for line, text in enumerate(source.splitlines(), 1):
        if not text.lstrip().startswith(("#", "!")):
            _, equals, value = text.partition("=")
            if equals:
                yield line, value


def production_rust(path):
    return (
        not {"test", "tests", "test_support", "fixtures", "examples"}.intersection(path.parts)
        and path.stem not in ("test", "tests", "test_support")
        and not path.stem.endswith(("_test", "_tests"))
    )


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    rust = sorted({
        file.relative_to(ROOT)
        for pattern in SOURCE_ROOTS
        for src in ROOT.glob(pattern)
        for file in src.rglob("*.rs")
        if production_rust(file.relative_to(src))
    })
    bundles = sorted(
        path.relative_to(ROOT)
        for pattern in (
            "platform/i18n/base/messages/*.properties",
            "platform/i18n/keyide/**/*.properties",
        )
        for path in ROOT.glob(pattern)
    )
    reviewed = unresolved = 0
    for paths, extract in ((rust, rust_literals), (bundles, property_values)):
        for path in paths:
            for start, literal in extract((ROOT / path).read_text(encoding="utf-8")):
                for line, text in enumerate(literal.splitlines(), start):
                    if MARKER.search(text):
                        location = path.as_posix()
                        reason = REVIEWED.get((location, text))
                        if reason is None:
                            unresolved += 1
                        else:
                            reviewed += 1
                        status = f"reviewed: {reason}" if reason else "needs review"
                        print(f"{location}:{line}: {json.dumps(text, ensure_ascii=False)} [{status}]")
    print(
        f"{unresolved} unreviewed, {reviewed} reviewed "
        f"({len(rust)} Rust files, {len(bundles)} i18n bundles)"
    )
    return int(bool(unresolved))


if __name__ == "__main__":
    raise SystemExit(main())
