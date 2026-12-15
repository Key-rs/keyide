#!/usr/bin/env python3
"""把 IntelliJ 的主题 JSON 一次性解成全量真值表，并与 keyide 的令牌表做差集。

用法（只读平台仓库，产物落 keyide/.scratch/，不入库）：

    python tools/theme_truth_table.py [--repo <intellij-community 根>] [--theme "Islands Dark"]

算法不自己发明，逐条对着平台加载器实现，源码行号都标在对应函数上：

* 主题 id -> 文件：`<themeProvider id=".." path="..">`（intellij.platform.ide.impl.xml:1016-1025）
* 继承链：`parentTheme` 自底向上递归（UITheme.kt:201-231 `loadFromJsonWithParent`）
* 合并粒度是**叶子键**而不是分组：先把 `ui` 展平成点键（UIThemeBean.kt:233 的 flatten 注释），
  再按"子键覆盖父键、父键其余保留"合并（UIThemeBean.kt:499-515 `importMapFromParentTheme`）
* 色板解析两遍 + 链式 + 环检测 + 未命中即透明并告警（ColorMap.kt:80-165）
* `ui` 的值先查色板、命中即是色，否则走字符串/数字/布尔解析（UITheme.kt:93-102）
* 十六进制是 RRGGBBAA，alpha 在最后（ColorHexUtil.java:28-37），且只有 `#` 开头且长度 <=9 才算色
  （uiThemeParser.kt:158 `isColorLike`）
* `*.` 开头的是通配规则，按后缀命中已有键（UITheme.kt:103-111 `addPattern`）
* `alt.` 前缀**唯一的消费者**是"工具窗口用不同底色"这个设置开关，与窗口焦点无关
  （LafManagerImpl.kt:1604-1615 `applyAltColors` + IdeBundle.properties:107-108 的文案）
"""

import argparse
import csv
import json
import re
import sys
from pathlib import Path

# 控制台在 Windows 上是 cp936，报告里有中文与 #hex，统一改 UTF-8。
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

# C 段只报"我们画面上已经存在或即将存在的区域"，其余（渐变、协作、试用横幅…）不进正文。
AREAS = ("ToolWindow", "DefaultTabs", "EditorTabs", "StatusBar", "TitlePane", "Header", "Panel",
         "List", "Tree", "Table", "Gutter", "FileStatus", "Bookmark", "Actions", "Button",
         "Label", "Border", "SearchField", "TabbedPane", "Notification", "WelcomeScreen", "*")

HEX = re.compile(r"^#([0-9a-fA-F]+)$")


def rgba_to_hex(r, g, b, a):
    if a == 255:
        return f"#{r:02X}{g:02X}{b:02X}"
    return f"#{r:02X}{g:02X}{b:02X}{a:02X}"


def parse_color(text):
    """照 ColorHexUtil.fromHexOrNull 的四种长度，alpha 缺省 255。解不出返回 None。"""
    if not isinstance(text, str) or not text.startswith("#"):
        return None
    body = text[1:]
    digits = [int(c, 16) for c in body] if all(c in "0123456789abcdefABCDEF" for c in body) else None
    if digits is None:
        return None
    n = len(digits)
    if n == 3:
        r, g, b = (d << 4 | d for d in digits)
        return (r, g, b, 255)
    if n == 4:
        r, g, b, a = (d << 4 | d for d in digits)
        return (r, g, b, a)
    if n == 6:
        h = digits
        return (h[0] << 4 | h[1], h[2] << 4 | h[3], h[4] << 4 | h[5], 255)
    if n == 8:
        h = digits
        return (h[0] << 4 | h[1], h[2] << 4 | h[3], h[4] << 4 | h[5], h[6] << 4 | h[7])
    return None


def is_color_like(text):
    """uiThemeParser.kt:158 —— 长度 <=9 且以 # 开头才当颜色试。"""
    return isinstance(text, str) and len(text) <= 9 and text.startswith("#")


def flatten(node, prefix="", out=None):
    """UIThemeBean.kt:233 的展平：`{"A":{"B":{"c":1}}}` -> `A.B.c = 1`。"""
    if out is None:
        out = {}
    for key, value in node.items():
        path = f"{prefix}.{key}" if prefix else key
        if isinstance(value, dict):
            flatten(value, path, out)
        elif isinstance(value, list):
            out[path] = ("array", json.dumps(value, ensure_ascii=False))
        else:
            out[path] = ("scalar", value)
    return out


def load_providers(repo):
    xml = repo / "platform/platform-impl/resources/intellij.platform.ide.impl.xml"
    if not xml.exists():
        raise SystemExit(f"找不到 themeProvider 注册表: {xml}")
    text = xml.read_text(encoding="utf-8", errors="replace")
    table = {}
    for m in re.finditer(r'<themeProvider\s+id="([^"]+)"\s+path="([^"]+)"', text):
        table[m.group(1)] = repo / "platform/platform-resources/src" / m.group(2).lstrip("/")
    return table


def read_theme(path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)


class Resolved:
    def __init__(self, theme_id, ui, ui_owner, palette, palette_owner, chain, problems):
        self.theme_id = theme_id
        self.ui = ui
        self.ui_owner = ui_owner
        self.palette = palette
        self.palette_owner = palette_owner
        self.chain = chain
        self.problems = problems


def build(theme_id, providers, cache, stack=()):
    """递归到链顶再自顶向下合并，等价于 loadFromJsonWithParent（UITheme.kt:201-231）。"""
    if theme_id in cache:
        return cache[theme_id]
    if theme_id in stack:
        raise SystemExit(f"parentTheme 成环: {' -> '.join(stack + (theme_id,))}")
    path = providers.get(theme_id)
    if path is None or not path.exists():
        # 链顶不在本仓库（例如产品自带的主题），按空主题处理。
        empty = Resolved(theme_id, {}, {}, {}, {}, [f"{theme_id}(<缺失>)"], [])
        cache[theme_id] = empty
        return empty

    bean = read_theme(path)
    parent_id = bean.get("parentTheme")
    parent = build(parent_id, providers, cache, stack + (theme_id,)) if parent_id else None

    # 合并叶子键，子覆盖父（UIThemeBean.kt:499-515）
    ui = dict(parent.ui) if parent else {}
    ui_owner = dict(parent.ui_owner) if parent else {}
    for key, tagged in flatten(bean.get("ui") or {}).items():
        ui[key] = tagged
        ui_owner[key] = theme_id

    raw_palette = dict(parent.palette_raw) if parent and hasattr(parent, "palette_raw") else {}
    palette_owner = dict(parent.palette_owner) if parent else {}
    for key, value in (bean.get("colors") or {}).items():
        raw_palette[key] = value
        palette_owner[key] = theme_id

    problems = list(parent.problems) if parent else []
    palette = resolve_palette(raw_palette, palette_owner, problems)

    out = Resolved(theme_id, ui, ui_owner, palette, palette_owner,
                   (parent.chain if parent else []) + [theme_id], problems)
    # 供上一级继续合并原始色板用
    out.palette_raw = raw_palette
    cache[theme_id] = out
    return out


def resolve_palette(raw, owner, problems):
    """ColorMap.kt:80-165 的两遍：先直接色值与一跳引用，再解长链，环与断链报警。"""
    direct, named, out = {}, {}, {}
    for key, value in raw.items():
        if is_color_like(value) and parse_color(value):
            direct[key] = parse_color(value)
        else:
            named[key] = value

    for key, hexval in direct.items():
        out[key] = (rgba_to_hex(*hexval), [f"{key}={raw[key]}"])

    for key, target in named.items():
        if target in direct:
            out[key] = (rgba_to_hex(*direct[target]), [key, target, f"{target}={raw[target]}"])
            continue
        if target not in raw:
            # :100-104 未映射 -> Gray.TRANSPARENT + warn
            problems.append(f"色板 {key} -> {target} 不存在（平台侧此处落透明）")
            out[key] = ("#00000000", [key, target, "<missing>"])
            continue
        # 链式解析，长度上界 = 色板条目数（:134-165）
        walked, cur = [key, target], target
        color = None
        for _ in range(len(raw) + 1):
            if cur in direct:
                color = direct[cur]
                break
            nxt = raw.get(cur)
            if nxt is None:
                problems.append(f"色板链断在 {cur}（起于 {key}）")
                break
            walked.append(cur)
            cur = nxt
        else:
            problems.append(f"色板成环，起于 {key}")
        if color is not None:
            walked.append(f"{cur}={raw[cur]}" if cur in direct else cur)
            out[key] = (rgba_to_hex(*color), walked)

    return out


def resolve_ui_value(key, tagged, palette):
    """UITheme.kt:93-102：先查色板（一跳命中即色），否则按原类型输出。"""
    kind, value = tagged
    if kind == "array":
        return "array", value, None
    if isinstance(value, str):
        if value in palette:
            hexval, chain = palette[value]
            return "color", hexval, [key, value] + chain[1:]
        if is_color_like(value):
            c = parse_color(value)
            if c:
                return "color", rgba_to_hex(*c), [key]
            return "hex-invalid", value, None
        if value == "transparent":
            return "transparent", "#00000000", [key]
        return "string", value, None
    if isinstance(value, bool):
        return "bool", str(value).lower(), None
    if isinstance(value, (int, float)):
        return "number", value, None
    return "other", value, None


def load_keyide(our_json):
    bean = read_theme(our_json)
    ide = bean["themes"][0]["ide"]
    pick = lambda section: {k: v for k, v in ide[section].items() if not k.startswith("_")}
    return {"palette": pick("palette"), "alias": pick("alias"), "components": pick("components")}


def main():
    ap = argparse.ArgumentParser()
    default_repo = Path(__file__).resolve().parents[3] / "_ref/intellij-community"
    ap.add_argument("--repo", default=str(default_repo))
    ap.add_argument("--theme", default="Islands Dark")
    ap.add_argument("--out", default=str(Path(__file__).resolve().parents[1] / ".scratch/theme-table"))
    args = ap.parse_args()

    repo = Path(args.repo)
    providers = load_providers(repo)
    if args.theme not in providers:
        raise SystemExit(f"未知主题 id：{args.theme}，可选：{', '.join(sorted(providers))}")

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    lines = []
    all_keys = {}
    for theme_id in providers:
        r = build(theme_id, providers, {})
        for key in r.ui:
            all_keys.setdefault(key, set()).add(theme_id)
        rows = []
        for key in sorted(r.ui):
            if key.startswith("alt."):
                continue
            kind, resolved, chain = resolve_ui_value(key, r.ui[key], r.palette)
            alt_kind, alt_resolved, _ = (None, None, None)
            if f"alt.{key}" in r.ui:
                alt_kind, alt_resolved, _ = resolve_ui_value(f"alt.{key}", r.ui[f"alt.{key}"], r.palette)
            rows.append({
                "key": key,
                "defined_in": r.ui_owner[key],
                "raw": r.ui[key][1] if r.ui[key][0] != "array" else r.ui[key][1],
                "kind": kind,
                "resolved": resolved,
                "chain": " -> ".join(str(c) for c in chain) if chain else "",
                "alt_setting_value": alt_resolved or "",
            })
        pattern_rows = []
        for key in sorted(r.ui):
            if key.startswith("*."):
                kind, resolved, chain = resolve_ui_value(key, r.ui[key], r.palette)
                pattern_rows.append({"key": key, "raw": r.ui[key][1], "kind": kind, "resolved": resolved})
        flat = {row["key"]: row for row in rows}
        for p in pattern_rows:
            # 通配按后缀命中（UITheme.kt:103-111），这里只报"该主题里有哪些后缀真的被接住了"
            tail = p["key"][1:]
            hit = [k for k in flat if k.endswith(tail)]
            if not hit:
                p["resolved"] += "  (本主题无匹配键)"
        fname = re.sub(r"[^A-Za-z0-9]+", "-", theme_id).lower() + "-ui.csv"
        with open(out_dir / fname, "w", newline="", encoding="utf-8-sig") as fh:
            w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()) if rows else ["key"])
            w.writeheader()
            w.writerows(rows)
        with open(out_dir / (re.sub(r"[^A-Za-z0-9]+", "-", theme_id).lower() + "-palette.csv"),
                  "w", newline="", encoding="utf-8-sig") as fh:
            w = csv.writer(fh)
            w.writerow(["palette_key", "resolved", "chain", "defined_in"])
            for k in sorted(r.palette):
                hexval, chain = r.palette[k]
                w.writerow([k, hexval, " -> ".join(str(c) for c in chain), r.palette_owner.get(k, "")])
        lines.append(f"{theme_id}: 叶子键 {len(rows)}，通配 {len(pattern_rows)}，色板 {len(r.palette)}，"
                     f"链 {' <- '.join(r.chain)}，告警 {len(r.problems)}")
        if theme_id == args.theme:
            lines.append("")
            lines.append(f"== 目标主题 {theme_id} 的通配规则 ==")
            for p in pattern_rows:
                lines.append(f"  {p['key']} = {p['resolved']}")
            if r.problems:
                lines.append("== 解析告警 ==")
                lines += [f"  {x}" for x in r.problems]

    target = build(args.theme, providers, {})
    our = load_keyide(Path(__file__).resolve().parents[1] / "src/theme/clion-islands-dark.json")

    # keyide 的 alias/components 各自解到最终色值（照同一套两遍+链式规则）
    ours = {}
    for section in ("alias", "components"):
        merged = dict(our["palette"])
        merged.update(our["alias"])
        merged.update(our["components"])
        for k, v in our[section].items():
            seen, cur, chain = set(), v, [k, v]
            while cur in merged and cur not in seen:
                seen.add(cur)
                nxt = merged[cur]
                chain.append(nxt)
                cur = nxt
                if is_color_like(cur) and parse_color(cur):
                    break
            final = cur if is_color_like(cur) and parse_color(cur) else f"未解出({cur})"
            ours[f"{section}:{k}"] = (final, chain)

    lines.append("")
    lines.append("== A. 我们抄的 components 键 vs 平台解析结果 ==")
    bad = 0
    for k, v in sorted(our["components"].items()):
        ours_final = next((f for kk, (f, _) in ours.items() if kk.endswith(f"components:{k}")), "?")
        entry = target.ui.get(k)
        if entry is None:
            # 区分"整条继承链都没有"（= 键名只活在代码默认或我们自造）与"别的主题有"。
            others = sorted({t for t in all_keys.get(k, set()) if t != args.theme})
            tag = "[全链无此键]" if k not in all_keys else f"[仅 {'/'.join(others)} 有]"
            lines.append(f"  {tag} {k} = {v} -> 我们解出 {ours_final}")
            bad += 1
            continue
        kind, plat, _ = resolve_ui_value(k, entry, target.palette)
        raw = entry[1]
        # 非颜色值（数字 / 布尔 / "0,12,0,16" 这类串）按原值比，别拿色板链去套。
        ours_cmp, plat_cmp = (ours_final, plat) if kind == "color" else (str(v), str(raw))
        flag = "OK" if str(ours_cmp).upper() == str(plat_cmp).upper() else "不等"
        if kind != "color":
            flag = "非色值"
        if flag == "不等":
            bad += 1
        lines.append(f"  [{flag}] {k}: 我们 {ours_cmp} / 平台 {plat_cmp} (原值 {raw})")

    lines.append("")
    lines.append("== B. 平台有、我们 alias 里同名但不同值的色板键 ==")
    for k, v in sorted(our["alias"].items()):
        if k in target.palette:
            plat = target.palette[k][0]
            mine = next((f for kk, (f, _) in ours.items() if kk == f"alias:{k}"), "?")
            if str(mine).upper() != str(plat).upper():
                lines.append(f"  [不等] {k}: 我们 {mine} / 平台 {plat}")

    lines.append("")
    lines.append(f"== C. 平台已解出颜色、但我们还没消费的键（只看 {len(AREAS)} 类画面区域） ==")
    consumed = set(our["components"])
    resolve_rs = Path(__file__).resolve().parents[1] / "src/theme/resolve.rs"
    if resolve_rs.exists():
        consumed |= set(re.findall(r'"([A-Za-z][A-Za-z0-9_.]*(?:\.[A-Za-z][A-Za-z0-9_.]*)+)"',
                                   resolve_rs.read_text(encoding="utf-8", errors="replace")))
    grouped, skipped = {}, 0
    for k, entry in target.ui.items():
        kind, resolved, _ = resolve_ui_value(k, entry, target.palette)
        if kind != "color" or k in consumed:
            continue
        head = k.split(".")[0]
        if head not in AREAS:
            skipped += 1
            continue
        grouped.setdefault(head, []).append((k, resolved, entry[1]))
    for prefix in sorted(grouped, key=lambda p: (-len(grouped[p]), p)):
        items = grouped[prefix]
        lines.append(f"  {prefix}  ({len(items)} 条)")
        for k, resolved, raw in items[:8]:
            lines.append(f"      {k} = {resolved}  <- {raw}")
        if len(items) > 8:
            lines.append(f"      ... 另有 {len(items) - 8} 条，见 {re.sub(r'[^A-Za-z0-9]+', '-', args.theme).lower()}-ui.csv")
    lines.append(f"  （区域外未消费的颜色键 {skipped} 条已略过）")

    lines.append("")
    lines.append("== D. alt 段（平台侧它是「工具窗口用不同底色」这个设置，不是窗口失焦） ==")
    alts = [k for k in target.ui if k.startswith("alt.")]
    for k in sorted(alts):
        base = k[4:]
        _, alt_val, _ = resolve_ui_value(k, target.ui[k], target.palette)
        _, base_val, _ = resolve_ui_value(base, target.ui[base], target.palette) if base in target.ui else (None, None, None)
        mark = "" if base in consumed else "   <- 我们未接"
        lines.append(f"  {base}: 常态 {base_val} / 设置开启 {alt_val}{mark}")
    lines.append(f"  alt 键总数 {len(alts)}")

    text = "\n".join(lines)
    (out_dir / "report.txt").write_text(text + "\n", encoding="utf-8")
    print(text)
    print(f"\n产物目录: {out_dir}")
    print(f"A 段不等/缺键条目: {bad}")


if __name__ == "__main__":
    sys.exit(main())
