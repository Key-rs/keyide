#!/usr/bin/env python3
"""Validate platform i18n resources (base bundles, official zh pack, Keyide overlay)."""
from __future__ import annotations

import hashlib
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
I18N = ROOT / "platform" / "i18n"
BASE = I18N / "base" / "messages"
PACK = I18N / "plugins" / "localization-zh" / "lib" / "localization-zh.jar"
SHA = I18N / "plugins" / "localization-zh" / "SHA256SUMS"
OVERLAY_ZH = I18N / "keyide" / "zh-CN" / "KeyideBundle_zh_CN.properties"
REQUIRED_OFFICIAL = [
    "IdeBundle",
    "ApplicationBundle",
    "UIBundle",
    "PlatformEditorBundle",
    "DiffBundle",
    "XDebuggerBundle",
    "VcsBundle",
    "LanguageAndRegionBundle",
    "NonModalWelcomeScreenBundle",
    "ActionsBundle",
    "LocalHistoryBundle",
]


def parse_properties(path: Path) -> dict[str, str]:
    text = path.read_text(encoding="utf-8-sig")
    result: dict[str, str] = {}
    logical = ""
    for raw in text.splitlines():
        line = raw.rstrip("\r")
        stripped = line.lstrip()
        if not logical and (not stripped or stripped[0] in "#!"):
            continue
        cont = line.endswith("\\") and not line.endswith("\\\\")
        piece = line[:-1] if cont else line
        logical += piece.lstrip() if logical else piece
        if cont:
            continue
        line = logical
        logical = ""
        escaped = False
        split = None
        for index, ch in enumerate(line):
            if escaped:
                escaped = False
                continue
            if ch == "\\":
                escaped = True
                continue
            if ch in "=:" or ch.isspace():
                split = index
                break
        if split is None:
            key, value = line.strip(), ""
        else:
            key = line[:split].strip()
            rest = line[split:].lstrip()
            if rest.startswith(("=", ":")):
                rest = rest[1:].lstrip()
            value = rest

        def unescape(value: str) -> str:
            out = []
            i = 0
            while i < len(value):
                if value[i] != "\\":
                    out.append(value[i])
                    i += 1
                    continue
                i += 1
                if i >= len(value):
                    out.append("\\")
                    break
                ch = value[i]
                mapping = {"t": "\t", "n": "\n", "r": "\r", "f": "\f"}
                if ch in mapping:
                    out.append(mapping[ch])
                    i += 1
                elif ch == "u" and i + 4 < len(value):
                    out.append(chr(int(value[i + 1 : i + 5], 16)))
                    i += 5
                else:
                    out.append(ch)
                    i += 1
            return "".join(out)

        result[unescape(key)] = unescape(value)
    return result


def placeholders(text: str) -> set[str]:
    return set(re.findall(r"\{[^{}]*\}", text))


def main() -> int:
    errors: list[str] = []
    warnings: list[str] = []
    for name in REQUIRED_OFFICIAL:
        if not (BASE / f"{name}.properties").is_file():
            errors.append(f"缺少基础 bundle: platform/i18n/base/messages/{name}.properties")
    if not PACK.is_file():
        errors.append("缺少官方中文语言包 localization-zh.jar")
        print("\n".join(errors))
        return 1
    if (ROOT / "products" / "idea" / "resources" / "i18n").exists():
        errors.append("产品目录 products/idea/resources/i18n 不得存在")
    digest = hashlib.sha256(PACK.read_bytes()).hexdigest()
    expected = SHA.read_text(encoding="utf-8").split()[0] if SHA.is_file() else ""
    if expected and digest != expected:
        errors.append("官方中文语言包 SHA-256 与 SHA256SUMS 不一致")
    try:
        with zipfile.ZipFile(PACK) as archive:
            names = set(archive.namelist())
            if "META-INF/plugin.xml" not in names:
                errors.append("官方语言包缺少 META-INF/plugin.xml")
            else:
                plugin_xml = archive.read("META-INF/plugin.xml").decode("utf-8")
                if 'languageBundle locale="zh-CN"' not in plugin_xml:
                    errors.append("官方语言包 plugin.xml 缺少 languageBundle locale=\"zh-CN\"")
            official_keys: set[str] = set()
            for name in REQUIRED_OFFICIAL:
                entry = f"messages/{name}.properties"
                if entry not in names:
                    errors.append(f"官方语言包缺少资源: {entry}")
                    continue
                zh = archive.read(entry).decode("utf-8")
                try:
                    zh_map = parse_properties_from_text(zh)
                except Exception as error:  # noqa: BLE001
                    errors.append(f"{entry} 解析失败: {error}")
                    continue
                official_keys.update(zh_map.keys())
                base_path = BASE / f"{name}.properties"
                if base_path.is_file():
                    base_map = parse_properties(base_path)
                    missing = sorted(set(base_map) - set(zh_map))
                    if missing:
                        warnings.append(
                            f"{name}: {len(missing)} 个基础 key 在官方中文包缺失（启动时回退英文）"
                        )
    except zipfile.BadZipFile as error:
        errors.append(f"官方语言包无法读取: {error}")
        print("\n".join(errors))
        return 1

    base_overlay_path = BASE / "KeyideBundle.properties"
    if not base_overlay_path.is_file():
        errors.append("缺少 KeyIDE overlay: platform/i18n/base/messages/KeyideBundle.properties")
    elif not OVERLAY_ZH.is_file():
        errors.append("缺少 KeyIDE 中文 overlay")
    else:
        en = parse_properties(base_overlay_path)
        zh = parse_properties(OVERLAY_ZH)
        if set(en) != set(zh):
            only_en = sorted(set(en) - set(zh))
            only_zh = sorted(set(zh) - set(en))
            errors.append(f"KeyIDE overlay key 不对称: only_en={only_en[:8]} only_zh={only_zh[:8]}")
        overlap = sorted(set(en) & official_keys)
        if overlap:
            errors.append(f"KeyIDE overlay 与官方 key 重叠: {overlap[:12]}")
        for key in sorted(set(en) & set(zh)):
            if placeholders(en[key]) != placeholders(zh[key]):
                errors.append(f"overlay 占位符不对称: {key}")

    for warning in warnings:
        print(f"warning: {warning}")
    for error in errors:
        print(f"error: {error}", file=sys.stderr)
    if errors:
        return 1
    print(
        f"i18n check passed: {len(REQUIRED_OFFICIAL)} official bundles, "
        f"overlay {len(parse_properties(OVERLAY_ZH))} keys"
    )
    return 0


def parse_properties_from_text(text: str) -> dict[str, str]:
    logical = ""
    result: dict[str, str] = {}
    for raw in text.splitlines():
        line = raw.rstrip("\r")
        stripped = line.lstrip()
        if not logical and (not stripped or stripped[0] in "#!"):
            continue
        cont = line.endswith("\\") and not line.endswith("\\\\")
        piece = line[:-1] if cont else line
        logical += piece.lstrip() if logical else piece
        if cont:
            continue
        line = logical
        logical = ""
        escaped = False
        split = None
        for index, ch in enumerate(line):
            if escaped:
                escaped = False
                continue
            if ch == "\\":
                escaped = True
                continue
            if ch in "=:" or ch.isspace():
                split = index
                break
        if split is None:
            continue
        key = line[:split].strip()
        rest = line[split:].lstrip()
        if rest.startswith(("=", ":")):
            rest = rest[1:].lstrip()
        result[unescape_properties(key)] = unescape_properties(rest)
    return result


def unescape_properties(value: str) -> str:
    out: list[str] = []
    i = 0
    while i < len(value):
        if value[i] != "\\":
            out.append(value[i])
            i += 1
            continue
        i += 1
        if i >= len(value):
            out.append("\\")
            break
        ch = value[i]
        mapping = {"t": "\t", "n": "\n", "r": "\r", "f": "\f"}
        if ch in mapping:
            out.append(mapping[ch])
            i += 1
        elif ch == "u" and i + 4 < len(value):
            out.append(chr(int(value[i + 1 : i + 5], 16)))
            i += 5
        else:
            out.append(ch)
            i += 1
    return "".join(out)


if __name__ == "__main__":
    raise SystemExit(main())
