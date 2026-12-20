// Synthetic metadata only. Passed to Moli at document start; never bundled.
(() => {
  const scenario = new URL(location.href).searchParams.get('case');
  const profile = (id, name, disabled = false) => ({id,name,disabled,identity:{email:null,plan:'TEST'},createdAt:1700000000,lastUsedAt:null,lastSyncedAt:1700000000});
  const disabledDefault = scenario === 'studio-disabled-default';
  const snapshot = {state:{profiles:[profile('a','Test A',disabledDefault),profile('b','Test B')],activeProfileId:'a',previousProfileId:null},
    settings:{vscodePath:null,codexPath:null,notificationsEnabled:true,quotaAlertsEnabled:false,smsEnabled:false,smsFrom:null,smsRecipient:null,smsConfigured:false},ipcReady:true,
    studioV2Enabled:scenario==='studio' || scenario==='studio-error' || disabledDefault,
    diagnostics:{windows:true,home:'TEST_HOME',authPresent:true,configPresent:true,storage:'unspecified',vscodePath:'TEST_Code.exe',codexPath:'TEST_codex.exe',recoveryPending:false}};
  window.testCalls = [];
  window.testErrors = [];
  addEventListener('error', event => window.testErrors.push(String(event.message)));
  addEventListener('unhandledrejection', event => window.testErrors.push(String(event.reason)));
  let nextCallback = 0;
  const callbacks = new Map();
  const listeners = new Map();
  const firstProject = {id:'project-a', name:'پروژهٔ فارسی', path:'D:/Fixture/پروژهٔ فارسی'};
  const secondProject = {id:'project-b', name:'Release notes', path:'D:/Fixture/Release notes'};
  let projectPicks = 0;
  const projectScopes = new Set();
  const projectDefaults = new Map();
  if (disabledDefault) {
    projectScopes.add('project-a/a');
    projectDefaults.set('project-a','a');
  }
  const studioLogins = new Map();
  const drafts = new Map();
  const commandArchives = new Map();
  let recoveries = [
    {intentId:'interrupted-1',createdAt:1700000000,nativeThreadId:'interrupted-thread-1',nativeTurnId:'interrupted-turn-1'},
    {intentId:'interrupted-2',createdAt:1700000001,nativeThreadId:null,nativeTurnId:null},
  ];
  let attachmentNumber = 0;
  const getDraft = ({projectId,profileId,threadId}) => {
    const key = `${projectId}/${profileId}/${threadId ?? ""}`;
    if (!drafts.has(key)) drafts.set(key,{prompt:"",revision:0,attachments:[]});
    return drafts.get(key);
  };
  let studioChat;
  const workflowPlans = new Map();
  const projectMemory = new Map();
  const workflowHandoffs = new Map();
  const deferredDrafts = [];
  let deferredNumber = 0;
  const steeringRecovery = new Map();
  let nextSteeringStatus = "accepted";
  window.setNextSteeringStatus = status => { nextSteeringStatus = status; };
  let nextStudioDispatchFailure = false;
  window.failNextStudioDispatch = () => { nextStudioDispatchFailure = true; };
  const tokenCounts = totalTokens => ({inputTokens:totalTokens-5,cachedInputTokens:2,cacheWriteInputTokens:null,
    outputTokens:5,reasoningOutputTokens:1,totalTokens});
  window.streamStudioTokens = (turnTotal, threadTotal) => {
    const budget = studioChat.snapshot.tokenBudget;
    studioChat.snapshot.usage = {thread:tokenCounts(threadTotal),latest:tokenCounts(20),turn:tokenCounts(turnTotal),
      modelContextWindow:200000,budget,budgetReached:budget!==null && turnTotal>=budget};
    studioChat.snapshot.revision++;
  };
  const skills = [
    {id:'a'.repeat(64),name:'project-fixture',description:'Project skill <b>safe</b>',source:'repo',
      external:false,enabled:true,available:true,dependencies:0},
    {id:'b'.repeat(64),name:'home-fixture',description:'Private home fixture',source:'user',
      external:true,enabled:true,available:true,dependencies:1},
    {id:'c'.repeat(64),name:'disabled-fixture',description:'Disabled by configuration',source:'repo',
      external:false,enabled:false,available:true,dependencies:0},
  ];
  window.streamStudioCommand = (state, output, exitCode = null, testOutput = null) => {
    studioChat.snapshot.commands = [{id:'command-1',command:'read-only fixture',state,output,exitCode,
      durationMs:exitCode === null ? null : 1250,redacted:exitCode !== null,truncated:false,testOutput}];
    studioChat.snapshot.revision++;
  };
  window.streamStudioMcp = (state, reauthenticationRequired = false) => {
    studioChat.snapshot.mcpStartup = [{name:'fixture-mcp',environmentId:null,state,reauthenticationRequired}];
    studioChat.snapshot.revision++;
  };
  window.requestStudioApproval = id => {
    if (!studioChat.snapshot.reviewChanges || studioChat.snapshot.state !== 'running') throw Error('Review must be active');
    studioChat.snapshot.approval = {id,kind:'file-change',files:[{path:'docs/fixture.md',operation:'update',moveTo:null,diff:'-old\n+<b>safe</b>'}],command:null,cwd:null,reason:null};
    studioChat.snapshot.revision++;
  };
  window.requestStudioCommandApproval = id => {
    if (!studioChat.snapshot.reviewChanges || studioChat.snapshot.state !== 'running') throw Error('Review must be active');
    studioChat.snapshot.approval = {id,kind:'command',files:[],command:'python -m pytest',cwd:'src',reason:'Run the requested tests'};
    studioChat.snapshot.revision++;
  };
  window.streamStudioChat = (text, state = 'running') => {
    if (!studioChat.snapshot.turnId) {
      studioChat.draft.prompt = "";
      studioChat.draft.revision++;
      studioChat.draft.attachments = studioChat.draft.attachments.filter(file => !studioChat.attachmentIds.includes(file.id));
    }
    studioChat.snapshot.threadId ??= 'new-fixture-thread';
    studioChat.snapshot.turnId ??= `fixture-turn-${studioChat.snapshot.id}`;
    studioChat.snapshot.messages = [{id:'assistant-fixture',text}];
    studioChat.snapshot.state = state;
    if (state === 'completed' && studioChat.retainCommandLogs) {
      const {id: intent, threadId} = studioChat.snapshot;
      commandArchives.set(`${studioChat.projectId}/${studioChat.profileId}/${threadId}`, [
        {intent,id:'archived-command',name:'Saved <b>command</b>',exitCode:7,partial:true,redacted:true,capturedAt:Date.parse('2026-12-19T13:00:00Z')/1000},
        {intent:'1',id:'older-command',name:'Earlier day command',exitCode:0,partial:false,redacted:false,capturedAt:Date.parse('2026-12-18T13:00:00Z')/1000},
      ]);
    }
    if (state !== 'running') studioChat.snapshot.approval = null;
    studioChat.snapshot.revision++;
  };
  window.completeStudioLogin = (profileId, matches) =>
    studioLogins.set(profileId, matches ? 'ready' : 'identity-mismatch');
  const fixtureProject = project => ({
    project,
    git: project.id === firstProject.id ? {root:project.path, branch:'feature/studio', linked:false} : null,
  });
  window.testEmit = (event, payload) => { for (const [id, listener] of listeners) if (listener.event === event) callbacks.get(listener.handler)?.({event,id,payload}); };
  const reading = (id, details = false) => ({profileId:scenario === 'wrong-profile' ? 'unrelated' : id,checkedAt:Math.floor(Date.now()/1000),
    ordinaryUsageAllowed:null,providerBlocked:scenario==='provider-block' && id==='a',resetCreditsAvailable:id==='a'?2:0,
    spendLimitReached:scenario==='provider-block' && id==='a',
    spendLimit:id==='a'?{remainingPercent:scenario==='provider-block'?0:32,resetsAt:Math.floor(Date.now()/1000)+86400}:null,
    windows:[{kind:'primary',usedPercent:id==='a'?23:38,durationMins:300,resetsAt:Math.floor(Date.now()/1000)+7200},
             {kind:'secondary',usedPercent:61,durationMins:10080,resetsAt:Math.floor(Date.now()/1000)+172800}],
    resetCredits:details && id==='a'?[{title:'Test reset credit',status:'available',expiresAt:Math.floor(Date.now()/1000)+86400}]:null,
    additionalLimits:details && id==='a'?[{id:'codex_test',name:'Test model',windows:[{kind:'primary',usedPercent:42,durationMins:60,resetsAt:null}]}]:[]});
  const usageError = id => {
    if (scenario !== 'usage-error') return null;
    return id === 'a'
      ? 'اعتبار دسترسی این حساب پایان یافته است. Codex می‌تواند نشست ذخیره‌شده را هنگام استفاده تمدید کند.'
      : 'Reading usage limits timed out. Try again shortly.';
  };
  const dashboard = () => ({records:snapshot.state.profiles.map(p=>({profileId:p.id,usage:usageError(p.id)?null:reading(p.id),error:usageError(p.id)})),refreshing:false,lastAlert:null,lastCheckedAt:Math.floor(Date.now()/1000),networkPausedUntil:scenario==='restricted-region'?Math.floor(Date.now()/1000)+900:null});
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {unregisterListener:()=>{}};
  window.__TAURI_INTERNALS__ = {
    transformCallback(callback) { const id = ++nextCallback; callbacks.set(id,callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command, args = {}) {
      if (command === 'snapshot') return structuredClone(snapshot);
      if (command === 'plugin:event|listen') { const id=++nextCallback; listeners.set(id,args); return id; }
      if (command === 'plugin:event|unlisten') { listeners.delete(args.eventId); return; }
      window.testCalls.push({command,args});
      if (command === 'read_studio_project_profile') return projectDefaults.get(args.projectId) ?? null;
      if (command === 'remember_studio_project_profile') {
        if (!snapshot.state.profiles.some(profile => profile.id === args.profileId && !profile.disabled)) throw 'profile';
        if (!projectScopes.has(`${args.projectId}/${args.profileId}`)) return false;
        projectDefaults.set(args.projectId,args.profileId);
        return true;
      }
      if (command === 'read_studio_resources') {
        return {logicalParallelism:8,totalMemoryMib:16384,availableMemoryMib:8192,
          occupiedRunSlots:0,currentDispatchLimit:1,managedConnections:0,managedConnectionLimit:4,additionalWorkerHint:3};
      }
      if (command === 'list_studio_active_runs') {
        const run = studioChat?.snapshot;
        if (!run || !['starting','running','stopping'].includes(run.state)) return [];
        return [{projectId:studioChat.projectId,profileId:studioChat.profileId,id:run.id,state:run.state,awaitingApproval:Boolean(run.approval)}];
      }
      if (command === 'list_studio_workflow_archive' || command === 'prune_studio_workflow_archive') {
        const plan=workflowPlans.get(args.projectId);
        if(!plan||plan.revision!==args.revision)throw 'draft-conflict';
        const prefix=args.projectId+"/";
        if(command==='prune_studio_workflow_archive'){
          const key=prefix+args.archived;
          const rows=workflowHandoffs.get(key)??[];
          if(args.archived<1||args.archived>=plan.revision||!rows.length||rows.length!==args.expectedCount)throw 'draft-conflict';
          workflowHandoffs.delete(key);
          return rows.length;
        }
        const revisions=[...workflowHandoffs.entries()].filter(([key,rows])=>key.startsWith(prefix)&&rows.length)
          .map(([key,rows])=>({revision:Number(key.slice(prefix.length)),count:rows.length})).sort((a,b)=>b.revision-a.revision);
        return {currentRevision:plan.revision,total:revisions.reduce((sum,row)=>sum+row.count,0),capacity:96,revisions};
      }
      if (command === 'list_studio_workflow_handoffs' || command === 'current_studio_workflow_handoffs') {
        if (![firstProject.id,secondProject.id].includes(args.projectId)) throw 'unknown';
        if(command==='current_studio_workflow_handoffs'&&workflowPlans.get(args.projectId)?.revision!==args.revision)throw 'draft-conflict';
        return structuredClone(workflowHandoffs.get(args.projectId+"/"+args.revision)??[]);
      }
      if (command === 'record_studio_workflow_handoff') {
        const plan=workflowPlans.get(args.projectId);
        const task=plan?.tasks.find(row=>row.id===args.taskId);
        const key=args.projectId+"/"+args.revision;
        const rows=workflowHandoffs.get(key)??[];
        if (!task||plan.revision!==args.revision||rows.some(row=>row.taskId===task.id)
            ||!task.dependsOn.every(id=>rows.some(row=>row.taskId===id))) throw 'draft-conflict';
        rows.push(structuredClone({taskId:task.id,report:args.report}));
        workflowHandoffs.set(key,rows);
        return null;
      }
      if (command === 'read_studio_project_memory'||command === 'save_studio_project_memory') {
        if (![firstProject.id,secondProject.id].includes(args.projectId)) throw 'unknown';
        const saved=projectMemory.get(args.projectId)??{revision:0,notes:{architecture:"",constraints:"",evidence:"",openIssues:""}};
        if(command==='read_studio_project_memory')return structuredClone(saved);
        if(saved.revision!==args.revision)throw 'draft-conflict';
        const revision=saved.revision+1;
        projectMemory.set(args.projectId,structuredClone({revision,notes:args.notes}));
        return revision;
      }
      if (command === 'read_studio_workflow') {
        if (![firstProject.id,secondProject.id].includes(args.projectId)) throw 'unknown';
        return structuredClone(workflowPlans.get(args.projectId) ?? {revision:0,tasks:[]});
      }
      if (command === 'save_studio_workflow') {
        if (![firstProject.id,secondProject.id].includes(args.projectId)) throw 'unknown';
        const previous=workflowPlans.get(args.projectId) ?? {revision:0};
        if(previous.revision!==args.revision)throw 'draft-conflict';
        const revision=args.revision+1;
        workflowPlans.set(args.projectId,structuredClone({revision,tasks:args.tasks}));
        return revision;
      }
      if (command === 'list_studio_projects') return [firstProject];
      if (command === 'choose_studio_project') return projectPicks++ === 0 ? fixtureProject(secondProject) : null;
      if (command === 'open_studio_project') {
        if (args.id !== firstProject.id) throw 'unknown';
        return fixtureProject(firstProject);
      }
      if (command === 'search_studio_project') {
        const {projectId,query}=args;
        if (![firstProject.id,secondProject.id].includes(projectId)) throw 'unknown';
        const gitInventory = projectId === firstProject.id;
        const path = gitInventory ? 'src/یادداشت.md' : 'release.txt';
        const file = {path,source:gitInventory?'tracked':'local',size:24,modifiedAt:1700000000,sha256:'7'.repeat(64),
          lines:query.mode==='text'?[{number:7,excerpt:'needle <b>safe</b>'}]:[],moreLines:false};
        return {files:[file],inspected:3,skipped:1,limited:false,gitInventory};
      }
      if (command === 'list_studio_project_changes') {
        if (args.projectId !== firstProject.id) throw 'git-worktree';
        return {changes:[
          {id:'fixture-staged',path:'یادداشت.md',area:'staged',status:'modified'},
          {id:'fixture-working',path:'یادداشت.md',area:'working',status:'modified'},
          {id:'fixture-protected',path:'.env',area:'untracked',status:'added'},
        ],truncated:false};
      }
      if (command === 'read_studio_project_patch') {
        if (args.projectId !== firstProject.id) throw 'git-worktree';
        if (args.changeId === 'fixture-protected') return {kind:'protected'};
        if (args.changeId === 'fixture-staged') return {kind:'text',patch:'@@ -1 +1 @@\n-Previous\n+Staged <script>\n',truncated:false};
        return {kind:'text',patch:'@@ -1 +1 @@\n-Staged\n+Working tree\n',truncated:false};
      }
      if (['studio_scope_status', 'authorize_studio_scope', 'begin_studio_login', 'list_studio_threads', 'list_codex_threads'].includes(command)) {
        const {projectId, profileId} = args;
        const key = `${projectId}/${profileId}`;
        if (!snapshot.state.profiles.some(profile => profile.id === profileId && !profile.disabled)) throw 'profile';
        if (command === 'authorize_studio_scope') {
          projectScopes.add(key);
          projectDefaults.set(projectId,profileId);
        }
        const status = projectScopes.has(key) ? studioLogins.get(profileId) ?? 'signed-out' : 'unbound';
        if (command === 'begin_studio_login') {
          if (status === 'unbound') throw 'scope';
          studioLogins.set(profileId, 'signing-in');
          return 'signing-in';
        }
        if (command === 'list_studio_threads') {
          if (status !== 'ready') throw 'account';
          if (args.cursor === 'fixture-next') {
            return {threads:[{id:'fixture-thread-2',name:'Another saved discussion'}],hasMore:false,nextCursor:null};
          }
          return {threads:[{id:'fixture-thread',name:'Saved project discussion'}],hasMore:true,nextCursor:'fixture-next'};
        }
        if (command === 'list_codex_threads') {
          if (status !== 'ready') throw 'account';
          return {threads:[
            {id:'native-fixture-thread',name:'Codex app discussion'},
            {id:'native-fixture-thread-2',name:'Codex app follow-up'},
          ],hasMore:false,nextCursor:null};
        }
        return status;
      }
      if (command === 'check_studio_runtime') {
        if (scenario === 'studio-error') throw 'unsupported';
        await new Promise(resolve => { window.completeStudioCheck = resolve; });
        return;
      }
      if (command === 'list_studio_recoveries') {
        const {projectId,profileId} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        return structuredClone(recoveries);
      }
      if (command === 'mark_studio_recovery_reviewed') {
        const {projectId,profileId,intentId} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        recoveries = recoveries.filter(item => item.intentId !== intentId);
        return;
      }
      if (command === 'list_studio_models') {
        if (!projectScopes.has(`${args.projectId}/${args.profileId}`) || studioLogins.get(args.profileId) !== 'ready') throw 'account';
        return {complete:true,models:[{id:"fixture-model",model:"fixture-model",displayName:"Fixture model",
          defaultReasoningEffort:"medium",supportedReasoningEfforts:[{reasoningEffort:"low",description:""},{reasoningEffort:"medium",description:""}],
          inputModalities:["text","image"],isDefault:true}]};
      }
      if (command === 'list_studio_skills') {
        const {projectId,profileId} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        return {skills:structuredClone(skills),skipped:0,discoveryErrors:0};
      }
      if (command === 'inspect_studio_configuration') {
        const {projectId,profileId} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        return {
          model:'fixture-model',provider:'openai',configuredSandbox:'read-only',configuredApproval:'never',
          hooksEnabled:false,
          layers:{items:[{source:'project',active:false},{source:'user',active:true}],limited:false},
          mcp:{items:[{name:'fixture-mcp',enabled:true,required:false,transport:'http',source:'user'}],limited:false},
          requirements:{status:'ready',value:{managed:true,sandboxModes:['read-only'],approvalPolicies:['never'],allowLocal:null}},
          hooks:{status:'unsupported'},windowsSandbox:{status:'ready',value:'updateRequired'},
          sources:[{scope:'project',instructions:'TEAM_GUIDE.md',rules:{items:['workspace.rules'],limited:false},readable:true}],
        };
      }
      if (command === 'read_studio_token_ledger') {
        const {projectId,profileId,threadId}=args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        const totals = {recordedTurns:2,measuredTurns:1,totalTokens:125};
        return {project:totals,thread:threadId ? totals : null,
          recent:[{model:'fixture-model',provider:'openai',turn:tokenCounts(125),threadTokens:221,budgetTokens:123,recordedAt:1700000000}]};
      }
      if (command === 'list_studio_command_logs' || command === 'read_studio_command_log') {
        const {projectId,profileId,request} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        const logs = commandArchives.get(`${projectId}/${profileId}/${request?.threadId ?? args.threadId}`) ?? [];
        if (command === 'list_studio_command_logs') return structuredClone(logs);
        if (!logs.some(log => log.intent === request.intent && log.id === request.commandId)) throw 'storage';
        if (request.offset === 0) return {text:'First <b>safe</b> page',nextOffset:8192};
        if (request.offset === 8192) return {text:'Second page · پایان',nextOffset:null};
        throw 'storage';
      }
      if (command === 'start_studio_chat') {
        if (nextStudioDispatchFailure) { nextStudioDispatchFailure = false; throw 'turn-busy'; }
        const {projectId,profileId,prompt,threadId,options: {attachmentIds,shareExternal,reviewChanges,workspaceWrite = false,skillIds,shareExternalSkills,tokenBudget,retainCommandLogs,fullAccess = false,deferredId,modelChoice}} = args;
        if ([reviewChanges,workspaceWrite,fullAccess].filter(Boolean).length > 1) throw 'policy';
        if (modelChoice && (modelChoice.model !== 'fixture-model' || !['low','medium'].includes(modelChoice.effort))) throw 'model-unavailable';
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        const draft = getDraft(args);
        const selected = attachmentIds.map(id=>draft.attachments.find(file=>file.id===id));
        if (selected.some(file=>!file)) throw 'attachment-path';
        if (!shareExternal && selected.some(file=>file.external)) throw 'attachment-consent';
        const chosen = skillIds.map(id=>skills.find(skill=>skill.id===id && skill.available && skill.enabled));
        if (chosen.some(skill=>!skill)) throw 'skill-unavailable';
        if (!shareExternalSkills && chosen.some(skill=>skill.external)) throw 'skill-consent';
        if (deferredId !== undefined) {
          const index=deferredDrafts.findIndex(item=>item.id===deferredId && item.projectId===projectId &&
            item.profileId===profileId && item.threadId===threadId && item.draftRevision===draft.revision);
          if (index<0 || draft.prompt!==prompt || draft.attachments.length || fullAccess || workspaceWrite || reviewChanges ||
              shareExternal || shareExternalSkills || skillIds.length || attachmentIds.length ||
              ['starting','running','stopping'].includes(studioChat?.snapshot.state)) throw 'queue-invalid';
          deferredDrafts.splice(index,1);
        }
        const snapshot = {id:String((studioChat ? Number(studioChat.snapshot.id) : 0) + 1),revision:1,prompt,threadId,turnId:null,
          model:null,requestedReasoningEffort:modelChoice?.effort??null,messages:[],steeredMessages:[],attachmentNames:selected.map(file=>file.name),truncated:false,state:'starting',problem:null,
          approval:null,reviewChanges,workspaceWrite,fullAccess,commands:[],commandsLimited:false,commandLogProblem:false,skillNames:chosen.map(skill=>skill.name),mcpStartup:[],
          usage:null,tokenBudget,usageStorageProblem:false};
        studioChat = {projectId,profileId,snapshot,draft,attachmentIds,retainCommandLogs};
        return structuredClone(snapshot);
      }
      if (command === 'defer_studio_draft') {
        const {target,revision} = args;
        const draft = getDraft(target);
        if (!projectScopes.has(`${target.projectId}/${target.profileId}`) || studioLogins.get(target.profileId) !== 'ready') throw 'account';
        if (!draft.prompt.trim() || draft.attachments.length || revision !== draft.revision ||
            deferredDrafts.some(item=>item.projectId===target.projectId && item.profileId===target.profileId && item.threadId===target.threadId)) throw 'queue-invalid';
        const id = String(++deferredNumber);
        deferredDrafts.push({...target,id,draftRevision:revision,createdAt:1700000000});
        return id;
      }
      if (command === 'list_studio_deferred_drafts') {
        if (!projectScopes.has(`${args.projectId}/${args.profileId}`) || studioLogins.get(args.profileId) !== 'ready') throw 'account';
        return deferredDrafts.filter(item=>item.projectId===args.projectId && item.profileId===args.profileId).map(item=>{
          const draft = getDraft(item);
          return {id:item.id,threadId:item.threadId,draftRevision:item.draftRevision,createdAt:item.createdAt,
            unchangedTextOnly:draft.revision===item.draftRevision && !!draft.prompt && !draft.attachments.length,
            scopeHasUnfinishedTurn:false,threadHasUnresolvedSteering:false};
        });
      }
      if (command === 'cancel_studio_deferred_draft') {
        if (!projectScopes.has(`${args.projectId}/${args.profileId}`) || studioLogins.get(args.profileId) !== 'ready') throw 'account';
        const index = deferredDrafts.findIndex(item=>item.projectId===args.projectId && item.profileId===args.profileId && item.id===args.id);
        if (index<0) return false;
        deferredDrafts.splice(index,1);
        return true;
      }
      if(command==='stage_studio_workflow_draft'){
        const {target,source,revision,prompt}=args;
        const draft=getDraft(target);
        const plan=workflowPlans.get(target.projectId);
        const task=plan?.tasks.find(row=>row.id===source.taskId);
        const reports=workflowHandoffs.get(target.projectId+"/"+source.planRevision)??[];
        if(!projectScopes.has(`${target.projectId}/${target.profileId}`)||studioLogins.get(target.profileId)!=='ready'||
          target.threadId!==null||target.projectId!==source.projectId||draft.revision!==revision||draft.prompt!==""||draft.attachments.length||
          !task||plan.revision!==source.planRevision||reports.some(row=>row.taskId===source.taskId)||
          !task.dependsOn.every(id=>reports.some(row=>row.taskId===id))||
          (source.memoryRevision!==null&&projectMemory.get(target.projectId)?.revision!==source.memoryRevision))throw 'draft-conflict';
        draft.prompt=prompt;return ++draft.revision;
      }
      if (['read_studio_draft','save_studio_draft','choose_studio_attachments','add_studio_attachments','remove_studio_attachment'].includes(command)) {
        const draft = getDraft(args.target);
        if (command === 'save_studio_draft') {
          if (draft.revision !== args.revision) throw 'draft-conflict';
          draft.prompt = args.prompt;
          return ++draft.revision;
        }
        if (command === 'choose_studio_attachments') {
          draft.attachments.push({id:`attachment-${++attachmentNumber}`,name:'یادداشت.md',kind:'text',external:false,size:26,preview:'Note <b>safe</b>'});
        }
        if (command === 'add_studio_attachments') {
          for (const file of args.files) {
            const image = file.name.endsWith('.png');
            draft.attachments.push({id:`attachment-${++attachmentNumber}`,name:file.name,kind:image?'image':'text',external:true,size:40,
              preview:image?`data:image/png;base64,${file.data}`:'Dropped text'});
          }
        }
        if (command === 'remove_studio_attachment') draft.attachments = draft.attachments.filter(file=>file.id!==args.attachmentId);
        return structuredClone(draft);
      }
      if (command === 'list_studio_steering') {
        return structuredClone(steeringRecovery.get(JSON.stringify([args.projectId,args.profileId,args.threadId])) ?? []);
      }
      if (command === 'steer_studio_chat') {
        const snapshot = studioChat?.snapshot;
        if (studioChat?.projectId !== args.projectId || studioChat?.profileId !== args.profileId || snapshot.id !== args.id
          || snapshot.threadId !== args.threadId || snapshot.turnId !== args.turnId || snapshot.state !== 'running'
          || snapshot.reviewChanges || snapshot.approval) throw 'steering-unavailable';
        const draft = getDraft(args);
        if (draft.revision !== args.revision) throw 'draft-conflict';
        if (!draft.prompt.trim() || draft.attachments.length) throw 'steering-input';
        const key = JSON.stringify([args.projectId,args.profileId,args.threadId]);
        if (steeringRecovery.get(key)?.length) throw 'steering-blocked';
        const status = nextSteeringStatus;
        nextSteeringStatus = "accepted";
        if (status === "accepted") {
          snapshot.steeredMessages.push({id:String(snapshot.steeredMessages.length+1),text:draft.prompt});
          draft.prompt = ""; draft.revision++; snapshot.revision++;
        } else if (status === "unknown") {
          steeringRecovery.set(key,[{id:"fixture-steer",threadId:args.threadId,turnId:args.turnId,draftRevision:args.revision,status:"unknown",createdAt:1700000000}]);
        }
        return {status,draftCleared:status === "accepted"};
      }
      if (command === 'mark_studio_steering_reviewed') {
        if (['starting','running','stopping'].includes(studioChat?.snapshot.state)) throw 'turn-busy';
        const key = JSON.stringify([args.projectId,args.profileId,args.threadId]);
        const items = steeringRecovery.get(key) ?? [];
        if (!items.some(item=>item.id===args.intentId)) throw 'turn-intent';
        steeringRecovery.set(key,items.filter(item=>item.id!==args.intentId));
        return null;
      }
      if (command === 'read_studio_chat') {
        if (studioChat?.projectId !== args.projectId || studioChat?.profileId !== args.profileId) return null;
        const snapshot = studioChat.snapshot;
        if (args.threadId && args.threadId !== snapshot.threadId) return null;
        if (args.knownId && args.knownId !== snapshot.id) return null;
        return args.knownId === snapshot.id && args.knownRevision === snapshot.revision ? null : structuredClone(snapshot);
      }
      if (command === 'stop_studio_chat') {
        if (studioChat?.projectId !== args.projectId || studioChat?.profileId !== args.profileId || studioChat.snapshot.id !== args.id) throw 'scope';
        studioChat.snapshot.state = 'stopping';
        studioChat.snapshot.approval = null;
        studioChat.snapshot.revision++;
        return structuredClone(studioChat.snapshot);
      }
      if (command === 'resolve_studio_approval') {
        if (studioChat?.projectId !== args.projectId || studioChat?.profileId !== args.profileId ||
            studioChat.snapshot.id !== args.id || studioChat.snapshot.approval?.id !== args.approvalId) throw 'approval-stale';
        studioChat.snapshot.approval = null;
        studioChat.snapshot.revision++;
        return structuredClone(studioChat.snapshot);
      }
      if (command === 'studio_thread_history') {
        const {projectId,profileId,threadId,cursor} = args;
        if (!projectScopes.has(`${projectId}/${profileId}`) || studioLogins.get(profileId) !== 'ready') throw 'account';
        if (threadId === 'new-fixture-thread') return {messages:[],nextCursor:null};
        if (threadId === 'interrupted-thread-1') return {messages:[
          {id:'interrupted-user',turnId:'interrupted-turn-1',role:'user',text:'Interrupted request for review (synthetic fixture)',truncated:false},
          {id:'interrupted-assistant',turnId:'interrupted-turn-1',role:'assistant',text:'Saved response before interruption (synthetic fixture)',truncated:false},
        ],nextCursor:null};
        if (threadId !== 'fixture-thread') throw 'scope';
        if (cursor === 'fixture-older') return {messages:[{id:'early',turnId:'early-turn',role:'user',text:'پیام قدیمی‌تر',truncated:false}],nextCursor:null};
        return {messages:[
          {id:'saved-question',turnId:'stored-turn',role:'user',text:'پرسش ذخیره‌شده',truncated:false},
          {id:'saved-reply',turnId:'stored-turn',role:'assistant',text:'پاسخ ذخیره‌شده <b>safe</b>',truncated:false},
        ],nextCursor:'fixture-older'};
      }
      if (command === 'read_codex_thread_history') {
        if (!projectScopes.has(`${args.projectId}/${args.profileId}`) || studioLogins.get(args.profileId) !== 'ready') throw 'account';
        if (!['native-fixture-thread','native-fixture-thread-2'].includes(args.threadId)) throw 'scope';
        return {messages:[
          {id:'native-user',turnId:'native-turn',role:'user',text:'Question from Codex',truncated:false},
          {id:'native-assistant',turnId:'native-turn',role:'assistant',text:args.threadId === 'native-fixture-thread'
            ? 'Saved Codex answer' : 'Second Codex answer',truncated:false},
        ],nextCursor:null};
      }
      if (command === 'read_all_profile_usage') return dashboard();
      if (command === 'read_profile_usage' || command === 'read_usage') {
        const id = args.profileId ?? snapshot.state.activeProfileId;
        const error = usageError(id);
        if (error) throw error;
        if (scenario === 'usage-race' && id === 'a') await new Promise(resolve => setTimeout(resolve,3000));
        return reading(id, true);
      }
      if (command === 'move_profile') {
        const index = snapshot.state.profiles.findIndex(p=>p.id===args.id);
        const target = index + (args.direction==='up'?-1:1);
        [snapshot.state.profiles[index],snapshot.state.profiles[target]] = [snapshot.state.profiles[target],snapshot.state.profiles[index]];
        return;
      }
      if (command === 'set_profile_disabled') {
        snapshot.state.profiles.find(profile => profile.id === args.id).disabled = args.disabled;
        return;
      }
      if (command === 'save_settings') {
        const configured = args.clearSmsKey ? false : Boolean(args.smsApiKey || snapshot.settings.smsConfigured);
        snapshot.settings = {...args.settings,smsConfigured:configured}; return;
      }
      if (command === 'send_test_sms' || command === 'test_notification' || command === 'open_logs') return;
      if (command === 'begin_profile_login') return 'TEST_LOGIN_ID';
      if (command === 'finish_profile_login' || command === 'cancel_profile_login') return;
      if (command === 'configure_file_storage') { snapshot.diagnostics.storage = 'file'; return; }
      if (command === 'switch_profile') {
        if (snapshot.diagnostics.storage !== 'file') throw new Error('TEST_STORAGE_MODE');
        snapshot.state.previousProfileId=snapshot.state.activeProfileId;
        snapshot.state.activeProfileId=args.id; return;
      }
      if (command === 'open_vscode') return;
      throw new Error(`Unexpected fixture command ${command}`);
    }
  };
})();
