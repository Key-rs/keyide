//! 设置目录：工具（R3-02 按 IDEA Community 2026.3 实机裁剪）。
//!
//! 本机 IDEA Community OSS 未捆绑 AI Assistant 与 Database 插件（插件目录无对应项），
//! 实机搜索也不显示 “AI Assistant”“数据库” 设置页，故移除 `tools.ai-assistant` 与
//! `group.tools.database` 子树；保留实机可见的 Features Trainer、Terminal、HTTP 客户端等页。

use super::tree::TreeNode;
use super::{group, leaf};

const DESC_TOOLS: &str =
    "配置与第三方应用程序的集成，指定 SSH 终端连接设置，管理服务器证书和任务，配置图表布局等";

pub fn tools() -> TreeNode {
    group(
        "group.tools",
        "工具",
        DESC_TOOLS,
        vec![
            leaf("tools.trusted-domains", "受信任的域"),
            leaf("tools.screen-forwarding", "屏幕转发"),
            leaf("tools.ssh-agent-forwarding", "SSH 代理转发"),
            leaf("tools.csv-formats", "CSV 格式"),
            leaf("tools.features-trainer", "Features Trainer"),
            leaf("tools.http-client", "HTTP 客户端"),
            leaf("tools.rsync", "Rsync"),
            leaf("tools.ssh-console", "SSH 终端"),
            leaf("tools.ssh-config", "SSH 配置"),
            leaf("tools.web-browsers", "Web 浏览器和预览"),
            leaf("tools.xpath", "XPath 查看器"),
            leaf("tools.actions-on-save", "保存时的操作"),
            leaf("tools.feature-suggester", "功能建议程序"),
            leaf("tools.startup-tasks", "启动任务"),
            leaf("tools.diagrams", "图表"),
            leaf("tools.external-tools", "外部工具"),
            leaf("tools.diff-merge", "差异与合并"),
            leaf("tools.terminal", "终端"),
            leaf("tools.remote-external-tools", "远程 SSH 外部工具"),
        ],
    )
}
