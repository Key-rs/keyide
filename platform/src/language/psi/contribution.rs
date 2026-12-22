//! `PsiSink`：把静态受信语言包贡献的 `PsiLanguageProvider` 注册进 Application `PsiProviderRegistry`。

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};

struct PsiSink;

impl ContributionSink for PsiSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Psi
    }

    fn validate(
        &self,
        _application: &Application,
        _owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for contribution in &batch.psi {
            let provider = &contribution.provider;
            if provider.id().trim().is_empty() {
                return Err("PSI provider id 不能为空".to_string());
            }
            let languages = provider.languages();
            if languages.is_empty() {
                return Err(format!("PSI provider {} 未声明任何语言", provider.id()));
            }
            for language in languages {
                let language = language.trim();
                if language.is_empty() {
                    return Err(format!("PSI provider {} 含空语言 id", provider.id()));
                }
                if !seen.insert(language.to_string()) {
                    return Err(format!("PSI 语言提供者重复: {language}"));
                }
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let registry = application.psi_registry();
        let providers: Vec<_> = batch
            .psi
            .iter()
            .map(|contribution| contribution.provider.clone())
            .collect();
        if !registry.register_owned_batch(owner.plugin, &providers) {
            return Err(format!(
                "PSI provider 注册失败（缺少语言声明）: {} 个贡献",
                providers.len()
            ));
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        application.psi_registry().unregister_owner(owner.plugin)
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(Rc::new(PsiSink));
}
