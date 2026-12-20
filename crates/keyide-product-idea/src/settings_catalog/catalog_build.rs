//! 设置目录：构建、执行、部署（R3-02 按 IDEA Community 2026.3 实机裁剪）。
//!
//! 实机证据（`.scratch/idea-ref/settings/idea-settings-cmake.png`）：在 IDEA Community 2026.3
//! 搜索 CMake 返回树空态 “Nothing to show”，本机 OSS 插件目录也没有 CMake / Docker / 云 /
//! 嵌入式 / 动态分析 / Python / Cargo 等插件。故移除这些 Ultimate/CLion 独有页面；
//! 保留产品已接通的运行配置/调试适配器/测试命令页、平台层覆盖率与运行目标页、调试器配置页。

use super::tree::{NodeKind, TreeNode};
use super::{group, leaf, live};

const DESC_BUILD: &str = "配置项目执行设置，设置部署选项并自定义调试器行为";
const DESC_RUN: &str =
    "编辑当前活动运行配置的名称、程序、参数与工作目录，保存后写入项目设置并刷新 RunRuntime。";
const DESC_DEBUG: &str =
    "配置调试适配器（DAP）的命令、参数与环境变量，保存后写入工程设置并重载当前调试会话。";
const DESC_TEST: &str =
    "配置测试命令的名称、程序、参数与工作目录，保存后写入工程设置并重新发现测试套件。";

pub fn build() -> TreeNode {
    group(
        "group.build",
        "构建、执行、部署",
        DESC_BUILD,
        vec![
            live(
                "run",
                "运行配置",
                DESC_RUN,
                NodeKind::Run,
                "run 运行 配置 程序 python 执行",
            )
            .project_scoped(),
            live(
                "debug",
                "调试适配器",
                DESC_DEBUG,
                NodeKind::Debug,
                "debug 调试 调试器 dap gdb lldb 适配器",
            )
            .project_scoped(),
            live(
                "test",
                "测试命令",
                DESC_TEST,
                NodeKind::Test,
                "test 测试 unittest 命令",
            )
            .project_scoped(),
            group(
                "build.maven",
                "Maven",
                "配置 Maven 项目导入、忽略文件、运行程序与测试运行。",
                vec![
                    leaf("build.maven.importing", "导入"),
                    leaf("build.maven.ignored-files", "已忽略的文件"),
                    leaf("build.maven.runner", "运行程序"),
                    leaf("build.maven.test-running", "运行测试"),
                ],
            )
            .project_scoped(),
            group(
                "build.gradle",
                "Gradle",
                "配置 Gradle 构建工具与 XDL 支持。",
                vec![leaf("build.gradle.xdl", "XDL")],
            )
            .project_scoped(),
            group(
                "build.compiler",
                "编译器",
                "配置 Java/Kotlin 编译器、注解处理器、验证与 RMI 编译。",
                vec![
                    leaf("build.compiler.java", "Java 编译器"),
                    leaf("build.compiler.excludes", "排除"),
                    leaf("build.compiler.annotation-processors", "注解处理器"),
                    leaf("build.compiler.validation", "验证"),
                    leaf("build.compiler.rmi", "RMI 编译器"),
                    leaf("build.compiler.kotlin", "Kotlin 编译器"),
                ],
            )
            .project_scoped(),
            leaf("build.remote-jar-repositories", "远程 Jar 仓库").project_scoped(),
            group(
                "build.debugger",
                "调试器",
                "配置 DAP 调试器、调试服务器与调试配置文件。",
                vec![
                    leaf("build.debugger.dap", "DAP 调试器"),
                    leaf("build.debugger.server", "调试服务器"),
                    leaf("build.debugger.profiles", "调试配置文件"),
                ],
            ),
            leaf("build.coverage", "覆盖率"),
            leaf("build.run-targets", "运行目标"),
        ],
    )
}
