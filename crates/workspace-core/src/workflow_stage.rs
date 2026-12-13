//! Explicit transfer to an empty, authorized new-chat draft, not dispatch.
use super::{project_folder, project_id, Catalog, RuntimeScope, WorkspaceError, MAX_DRAFT_BYTES};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct WorkflowDraftSource {
    pub project_id:String,
    pub plan_revision:u32,
    pub task_id:String,
    pub memory_revision:Option<u32>,
}

impl Catalog {
    pub fn stage_workflow_draft(&self,scope:&RuntimeScope,source:&WorkflowDraftSource,
        expected:u32,prompt:&str)->Result<u32,WorkspaceError>{
        self.stage_workflow_draft_with(scope,source,expected,prompt,&Dpapi)
    }

    fn stage_workflow_draft_with(&self,scope:&RuntimeScope,source:&WorkflowDraftSource,
        expected:u32,prompt:&str,protector:&impl Protector)->Result<u32,WorkspaceError>{
        if source.plan_revision==0||source.memory_revision==Some(0)||prompt.trim().is_empty()
            ||prompt.len()>MAX_DRAFT_BYTES||prompt.encode_utf16().count()>8192 {
            return Err(WorkspaceError::DraftConflict);
        }
        let project=project_id(&source.project_id)?;
        let next=expected.checked_add(1).ok_or(WorkspaceError::DraftConflict)?;
        let mut connection=self.connect()?;
        let tx=connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if project_folder(&tx,&project)?!=scope.project_folder {
            return Err(WorkspaceError::DraftConflict);
        }
        let belongs:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM runtime_scopes WHERE id=?1 AND project_id=?2)",
            params![scope.id,project],|row|row.get(0))?;
        if !belongs{return Err(WorkspaceError::DraftConflict);}
        let plan=Self::read_workflow_on(&tx,&project,protector)?;
        if plan.revision!=source.plan_revision{return Err(WorkspaceError::DraftConflict);}
        let task=plan.tasks.iter().find(|row|row.id==source.task_id).ok_or(WorkspaceError::DraftConflict)?;
        if task.title.trim().is_empty()||task.objective.trim().is_empty(){return Err(WorkspaceError::DraftConflict);}
        let reports=Self::read_handoffs_on(&tx,&project,source.plan_revision,protector)?;
        let seen:HashSet<&str>=reports.iter().map(|row|row.task_id.as_str()).collect();
        for row in &reports {
            let item=plan.tasks.iter().find(|item|item.id==row.task_id).ok_or(WorkspaceError::Storage)?;
            if item.title.trim().is_empty()||item.objective.trim().is_empty()
                ||!item.depends_on.iter().all(|dep|seen.contains(dep.as_str())){
                return Err(WorkspaceError::Storage);
            }
        }
        if seen.contains(task.id.as_str())||!task.depends_on.iter().all(|dep|seen.contains(dep.as_str())){
            return Err(WorkspaceError::DraftConflict);
        }
        if let Some(revision)=source.memory_revision {
            if Self::read_project_memory_on(&tx,&project,protector)?.revision!=revision{
                return Err(WorkspaceError::DraftConflict);
            }
        }
        let blocked:bool=tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM turn_intents WHERE scope_id=?1
                AND (finished_status IS NULL OR finished_status='review-required'))
             OR EXISTS(SELECT 1 FROM studio_draft_attachments WHERE scope_id=?1 AND slot='')
             OR EXISTS(SELECT 1 FROM studio_deferred_drafts WHERE scope_id=?1 AND slot='')",
            [&scope.id],|row|row.get(0))?;
        if blocked{return Err(WorkspaceError::DraftConflict);}
        // A genuinely empty text slot has a NULL prompt. Do not replace even
        // whitespace, an attached file, or an existing deferred draft.
        let (previous,current):(Option<Vec<u8>>,u32)=tx.query_row(
            "SELECT prompt,revision FROM studio_drafts WHERE scope_id=?1 AND slot=''",
            [&scope.id],|row|Ok((row.get(0)?,row.get(1)?))).optional()?.unwrap_or((None,0));
        if previous.is_some()||current!=expected{return Err(WorkspaceError::DraftConflict);}
        let payload=protector.protect(prompt.as_bytes()).map_err(|_|WorkspaceError::Storage)?;
        if payload.is_empty(){return Err(WorkspaceError::Storage);}
        tx.execute("INSERT INTO studio_drafts(scope_id,slot,revision,prompt) VALUES(?1,'',?2,?3)
            ON CONFLICT(scope_id,slot) DO UPDATE SET revision=excluded.revision,prompt=excluded.prompt",
            params![scope.id,next,payload])?;
        tx.commit()?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorkflowTask,ProjectNotes};
    use profile_vault::VaultError;
    use zeroize::Zeroizing;
    struct Fixture;
    impl Protector for Fixture {
        fn protect(&self,plain:&[u8])->Result<Vec<u8>,VaultError>{Ok(plain.to_vec())}
        fn unprotect(&self,data:&[u8])->Result<Zeroizing<Vec<u8>>,VaultError>{Ok(Zeroizing::new(data.to_vec()))}
    }
    fn task(n:u32,deps:Vec<String>)->WorkflowTask{
        WorkflowTask{id:format!("task-{n}"),title:"Task".into(),objective:"Goal".into(),role:"backend".into(),policy:"balanced".into(),depends_on:deps}
    }
    fn setup()->(tempfile::TempDir,Catalog,RuntimeScope,WorkflowDraftSource){
        let tmp=tempfile::tempdir().unwrap();
        let c=Catalog::new(tmp.path());
        let folder=tmp.path().join("a");std::fs::create_dir(&folder).unwrap();
        let project=c.add_folder(&folder).unwrap().project.id;
        let scope=c.authorize_scope(&project,&uuid::Uuid::new_v4().to_string()).unwrap();
        c.save_workflow_with(&project,0,vec![task(1,vec![]),task(2,vec!["task-1".into()])],&Fixture).unwrap();
        let source=WorkflowDraftSource{project_id:project,plan_revision:1,task_id:"task-1".into(),memory_revision:None};
        (tmp,c,scope,source)
    }
    #[test]
    fn staging_preserves_existing_draft_and_never_dispatches(){
        let (_tmp,c,scope,source)=setup();
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Ok(1));
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,1,"Replace",&Fixture),Err(WorkspaceError::DraftConflict));
        let conn=c.connect().unwrap();
        let stored:(Vec<u8>,u32)=conn.query_row("SELECT prompt,revision FROM studio_drafts WHERE scope_id=?1 AND slot=''",
            [&scope.id],|row|Ok((row.get(0)?,row.get(1)?))).unwrap();
        assert_eq!(stored,(b"Prepared".to_vec(),1));
        let intents:i64=conn.query_row("SELECT COUNT(*) FROM turn_intents",[],|row|row.get(0)).unwrap();
        assert_eq!(intents,0);
    }
    #[test]
    fn stale_plan_memory_missing_dependency_and_pending_turn_are_blocked(){
        let (_tmp,c,scope,mut source)=setup();
        source.task_id="task-2".into();
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        source.task_id="task-1".into();
        source.memory_revision=Some(1);
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        c.save_project_memory_with(&source.project_id,0,ProjectNotes::default(),&Fixture).unwrap();
        source.memory_revision=Some(2);
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        source.memory_revision=Some(1);
        c.record_turn_intent(&scope).unwrap();
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        c.save_workflow_with(&source.project_id,1,vec![task(1,vec![])],&Fixture).unwrap();
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
    }
    #[test]
    fn another_project_and_stale_draft_revision_are_rejected(){
        let (tmp,c,scope,source)=setup();
        let folder=tmp.path().join("b");std::fs::create_dir(&folder).unwrap();
        let b=c.add_folder(&folder).unwrap().project.id;
        let other=c.authorize_scope(&b,&uuid::Uuid::new_v4().to_string()).unwrap();
        assert_eq!(c.stage_workflow_draft_with(&other,&source,0,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,1,"Prepared",&Fixture),Err(WorkspaceError::DraftConflict));
        assert_eq!(c.stage_workflow_draft_with(&scope,&source,0,&"a".repeat(8193),&Fixture),Err(WorkspaceError::DraftConflict));
    }
}
