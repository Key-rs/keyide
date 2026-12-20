//! 命令面板的打分与排序内核（F-4）：纯函数、零视图依赖。

use std::cmp::Ordering;
use std::collections::HashSet;

use gpui_kit::{App, SharedString};

use super::kernel::{ActionId, Place};
use super::tree;

/// 单 contributor 的列表上限。
pub const LIMIT: usize = 30;

/// `/` = 命令前缀。
pub const COMMAND_PREFIX: char = '/';

/// 命中域，只两档。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    Name,
    Group,
}

/// 一条候选：`tree(Place::ActionSearch)` 摊平出来的一个动作行。
pub struct Candidate {
    pub id: ActionId,
    pub title: SharedString,
    pub group: SharedString,
    #[allow(dead_code)]
    pub icon: Option<SharedString>,
    pub enabled: bool,
}

/// 摊平 + 去重（同一 id 取首次出现）；菜单树与命令面板共用的同一数据源。
pub fn candidates(cx: &App) -> Vec<Candidate> {
    let nodes = tree::tree(Place::ActionSearch, cx);
    candidates_from_nodes(&nodes)
}

/// 把动作树摊平为搜索候选（动作搜索索引与菜单树共用的纯函数）。
pub fn candidates_from_nodes(nodes: &[tree::Node]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut path = Vec::new();
    let mut seen = HashSet::new();
    walk(nodes, &mut path, &mut seen, &mut out);
    out
}

fn walk(
    nodes: &[tree::Node],
    path: &mut Vec<SharedString>,
    seen: &mut HashSet<ActionId>,
    out: &mut Vec<Candidate>,
) {
    for node in nodes {
        match node {
            tree::Node::Item {
                id,
                title,
                icon,
                enabled,
                ..
            } => {
                if seen.insert(id.clone()) {
                    out.push(Candidate {
                        id: id.clone(),
                        title: title.clone(),
                        group: path.join(" | ").into(),
                        icon: icon.clone(),
                        enabled: *enabled,
                    });
                }
            }
            tree::Node::Submenu {
                title, children, ..
            } => {
                path.push(title.clone());
                walk(children, path, seen, out);
                path.pop();
            }
            tree::Node::Separator => {}
        }
    }
}

fn rank(text: &str, pattern: &str) -> u8 {
    let folded = pattern.to_lowercase();
    let trimmed = text.strip_suffix("...").unwrap_or(text);
    if trimmed.to_lowercase() == folded {
        return 3;
    }
    let lowered = text.to_lowercase();
    if lowered.starts_with(&folded) {
        return 2;
    }
    if lowered.contains(&folded) {
        return 1;
    }
    0
}

fn degree(candidate: &Candidate, pattern: &str) -> u8 {
    rank(&candidate.title, pattern) + 1
}

fn weight(candidate: &Candidate) -> u8 {
    if candidate.enabled { 0 } else { 2 }
}

fn mode(candidate: &Candidate, pattern: &str) -> Option<Mode> {
    if rank(&candidate.title, pattern) > 0 {
        Some(Mode::Name)
    } else if rank(&candidate.group, pattern) > 0 {
        Some(Mode::Group)
    } else {
        None
    }
}

struct Ranked<'a> {
    candidate: &'a Candidate,
    degree: u8,
    weight: u8,
    mode: Mode,
}

fn compare(a: &Ranked, b: &Ranked) -> Ordering {
    b.degree
        .cmp(&a.degree)
        .then_with(|| a.weight.cmp(&b.weight))
        .then_with(|| a.mode.cmp(&b.mode))
        .then_with(|| {
            let a_text = folded_text(a.candidate);
            let b_text = folded_text(b.candidate);
            a_text.cmp(&b_text)
        })
        .then_with(|| text_len(a.candidate).cmp(&text_len(b.candidate)))
        .then_with(|| {
            let a_group: &str = a.candidate.group.as_ref();
            let b_group: &str = b.candidate.group.as_ref();
            a_group.cmp(b_group)
        })
        .then_with(|| a.candidate.id.as_str().cmp(b.candidate.id.as_str()))
}

fn folded_text(candidate: &Candidate) -> String {
    let title: &str = candidate.title.as_ref();
    title.strip_suffix("...").unwrap_or(title).to_lowercase()
}

fn text_len(candidate: &Candidate) -> usize {
    candidate.title.chars().count()
}

/// 命令面板的整条查询管线：命令前缀短路 → 命中域过滤 → 打分排序 → 截断。
#[allow(dead_code)]
pub fn search<'a>(query: &str, candidates: &'a [Candidate]) -> Vec<&'a Candidate> {
    if query.starts_with(COMMAND_PREFIX) {
        return Vec::new();
    }
    let mut ranked: Vec<Ranked> = candidates
        .iter()
        .filter_map(|candidate| {
            mode(candidate, query).map(|mode| Ranked {
                candidate,
                degree: degree(candidate, query),
                weight: weight(candidate),
                mode,
            })
        })
        .collect();
    ranked.sort_by(compare);
    ranked.truncate(LIMIT);
    ranked.into_iter().map(|entry| entry.candidate).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, title: &str, group: &str, enabled: bool) -> Candidate {
        Candidate {
            id: ActionId::new(id),
            title: title.into(),
            group: group.into(),
            icon: None,
            enabled,
        }
    }

    #[test]
    fn rank_walks_the_four_platform_rungs() {
        // 四档期望值抄自 `GotoActionModel.java:324-329` 的 getRank 阶梯：
        // 3 = equalsIgnoreCase(trimEnd(text, "..."), pattern)；2 = 前缀；1 = 包含；0 = 都不中。
        assert_eq!(rank("全部保存(S)", "全部保存(S)"), 3, "全等（含助记符）");
        assert_eq!(rank("退出(X)...", "退出(X)"), 3, "剥掉尾巴 ... 之后全等");
        assert_eq!(rank("Open", "open"), 3, "全等这一档也不分大小写");
        assert_eq!(rank("全部保存", "全部"), 2, "前缀档");
        assert_eq!(rank("查找操作", "找操"), 1, "包含档");
        assert_eq!(
            rank("打开(O)…", "退出"),
            0,
            "无交集（注意这条标题用的是单字符 …）"
        );
        assert_eq!(
            rank("全部保存(S)", ""),
            2,
            "空 pattern 走前缀腿：starts_with 恒真"
        );
    }

    #[test]
    fn degree_is_rank_plus_one_for_every_candidate() {
        // `GotoActionModel.java:315-321`：degree = getRank(text)，非组动作再 +1。
        // 裁定 R4：Entry 没有"组动作"位，全体候选按非组动作一律 +1。
        let hit = c("SaveAll", "全部保存(S)", "文件(F)", true);
        let miss = c("Print", "打印(P)…", "文件(F)", true);
        assert_eq!(degree(&hit, "全部保存(S)"), 4, "rank 3 + 1");
        assert_eq!(degree(&hit, "全部"), 3, "rank 2 + 1");
        assert_eq!(degree(&hit, "保存"), 2, "rank 1 + 1：包含但非前缀");
        assert_eq!(
            degree(&miss, "退出"),
            1,
            "rank 0 也 +1：组名命中的行就停在这一档"
        );
    }

    #[test]
    fn weight_separates_available_from_unavailable() {
        // `GotoActionModel.java:355-367`：isAvailable() → 0，否则 2；OptionDescription 的
        // 1/3 两档本期无数据。
        assert_eq!(weight(&c("Live", "终端", "窗口(W)", true)), 0);
        assert_eq!(weight(&c("Grey", "退出(X)", "文件(F)", false)), 2);
    }

    #[test]
    fn ordering_puts_degree_descending_then_enabled_first() {
        // 主序手算（compare 前两腿：degree 降 → weight 升）：
        //   exact  "全部"      rank 3 → degree 4（虽然灰，degree 先压过下面两行）
        //   enabled "全部项目"  rank 2 → degree 3，可用 → weight 0
        //   low    "全部保存(S)" rank 2 → degree 3，灰 → weight 2
        //   off    "打印(P)…"   标题与组名都不中 → 剔除
        let list = vec![
            c("low", "全部保存(S)", "文件(F)", false),
            c("exact", "全部", "文件(F)", false),
            c("enabled", "全部项目", "文件(F)", true),
            c("off", "打印(P)…", "文件(F)", true),
        ];
        let hits = search("全部", &list);
        let ids: Vec<&str> = hits.iter().map(|cand| cand.id.as_str()).collect();
        assert_eq!(
            ids,
            ["exact", "enabled", "low"],
            "degree 降序在前，同 degree 时可用行压过灰行"
        );
        assert_eq!(hits.len(), 3, "不命中的行不入选");
    }

    #[test]
    fn at_equal_degree_and_weight_name_beats_group() {
        // MatchMode 声明序 NAME 在 GROUP 前（`MatchMode.java:5`）。
        // 经 search() 这条腿打不了平：degree 只看标题（`GotoActionModel.java:315-321`），
        // 组名命中不抬 degree ⇒ Group 命中恒 degree==1、Name 命中恒 >=2，degree 腿先分胜负；
        // 但比较器照平台链保留这条腿（`GotoActionModel.java:634-636` 的首比），故直接对 compare 断言。
        let name = c("name-one", "终端", "视图(V)", true);
        let group = c("group-one", "项目", "终端", true);
        let by_name = Ranked {
            candidate: &name,
            degree: 3,
            weight: 0,
            mode: Mode::Name,
        };
        let by_group = Ranked {
            candidate: &group,
            degree: 3,
            weight: 0,
            mode: Mode::Group,
        };
        assert_eq!(compare(&by_name, &by_group), Ordering::Less);
        assert_eq!(compare(&by_group, &by_name), Ordering::Greater);
        // 端到端补一腿：真 search 里两行都命中时，Name 在前（经由 degree）。
        let pool = [name, group];
        let hits = search("终端", &pool);
        let ids: Vec<&str> = hits.iter().map(|cand| cand.id.as_str()).collect();
        assert_eq!(ids, ["name-one", "group-one"]);
    }

    #[test]
    fn full_ties_fall_through_text_length_group_then_id() {
        // 兜底链手算（裁定 R7 末档）：文本忽略大小写升 → 原文长度升 → 组名升 → id 升。
        // 输入故意乱序；全部可用、空查询 ⇒ 全体 rank 2 / degree 3 / weight 0 / Name。
        // 每一档都设计成"抽掉这一档就翻序"：文本小写若分大小写，Banana 会排到 apple 前；
        // 长度档抽掉，aa-long 会靠 id 抢到 zz-short 前；组名档抽掉，grp-a 会靠 id 抢到 grp-z 前。
        let list = vec![
            c("grp-a", "同级", "G2", true),
            c("one-b", "Banana", "", true),
            c("id-z", "平手", "G", true),
            c("aa-long", "abc...", "G", true),
            c("one-a", "apple", "", true),
            c("id-a", "平手", "G", true),
            c("zz-short", "abc", "G", true),
            c("grp-z", "同级", "G1", true),
        ];
        let hits = search("", &list);
        let ids: Vec<&str> = hits.iter().map(|cand| cand.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "zz-short", "aa-long", "one-a", "one-b", "grp-z", "grp-a", "id-a", "id-z"
            ],
            "小写文本升 abc<apple<banana<同级<平手；abc/abc... 剥尾同文靠原文长度；同级两条靠组名；平手两条只剩 id"
        );
    }

    #[test]
    fn the_text_leg_strips_the_trailing_ellipsis_before_comparing() {
        // `GotoActionModel.java:642`：文本腿比的是剥尾后的串。"ab..." 剥尾成 "ab"，
        // 是 "ab!z" 的前缀 ⇒ dots 在前；若不剥尾，第三字符 '.'（0x2E）会输给
        // '!'（0x21），顺序反转成 bang 在前——这条断言只在剥尾时成立。
        let list = vec![c("bang", "ab!z", "G", true), c("dots", "ab...", "G", true)];
        let hits = search("ab", &list);
        let ids: Vec<&str> = hits.iter().map(|cand| cand.id.as_str()).collect();
        assert_eq!(ids, ["dots", "bang"], "文本腿先剥尾再比");
    }

    #[test]
    fn an_empty_query_keeps_every_candidate_with_the_enabled_ones_first() {
        // 空查询的前提见 rank 的空 pattern 一档：starts_with("") 恒真 ⇒ 全体 rank 2。
        // weight 腿把可用的排前；灰行仍留在列表里（spec §1 全列），只按文本垫底。
        let list = vec![
            c("zoo", "退出(X)", "文件(F)", false),
            c("mid", "Banana", "编辑(E)", true),
            c("first", "apple", "编辑(E)", true),
        ];
        let hits = search("", &list);
        let ids: Vec<&str> = hits.iter().map(|cand| cand.id.as_str()).collect();
        assert_eq!(
            ids,
            ["first", "mid", "zoo"],
            "三条全入选（含灰行），可用在前、其余按文本升"
        );
    }

    #[test]
    fn search_truncates_to_the_limit() {
        // 35 条同构候选（全可用、无组、空查询 ⇒ 全体 degree 3 / weight 0 / Name），
        // 比较链落到"文本升"：标题是零填充两位数，升序即 01..36；再垫一条灰行
        // （weight 2，恒排最后）。期望前 30 条是 01..30 —— 从构造表数出，不回算。
        let mut list: Vec<Candidate> = (1..=35)
            .rev()
            .map(|n| c(&format!("kind-{n:02}"), &format!("操作 {n:02}"), "", true))
            .collect();
        list.push(c("tail", "操作 36", "", false));
        let hits = search("", &list);
        assert_eq!(hits.len(), LIMIT, "恰好截到 LIMIT 条");
        assert_eq!(
            LIMIT, 30,
            "单 contributor 上限 30（SearchEverywhereUI.java:216）"
        );
        let want: Vec<String> = (1..=30).map(|n| format!("操作 {n:02}")).collect();
        let got: Vec<String> = hits.iter().map(|cand| cand.title.to_string()).collect();
        assert_eq!(got, want, "返回的是排序后的前 LIMIT 条");
    }

    #[test]
    fn a_slash_prefixed_query_is_a_command_and_returns_nothing() {
        // 裁定 R3：keyide 没有任何 TopHitProvider 命令表（"/" 的语义见
        // `SearchTopHitProvider.kt:18`），命令查询一律落空；接入点留在 search 的参数缝上。
        // 夹具里带 `/` 字面量的候选是这条分支的钉子：生产标题/组名今天不含 `/`，
        // 没有它，删掉短路后三个查询经 mode 过滤同样得空，测试恒绿（复审发现 1）。
        // 有了它，删分支时 `/文件` 命中 rank 3、`/` 命中 rank 2 前缀，立刻红。
        let list = vec![
            c("a", "打开(O)…", "文件(F)", true),
            c("seam", "/文件", "", true),
        ];
        for query in ["/文件", "/op", "/"] {
            assert!(search(query, &list).is_empty(), "查询 {query:?} 该返回空");
        }
    }
}
