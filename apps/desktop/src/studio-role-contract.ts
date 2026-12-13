// Declarative role contracts; never execution grants or evidence of completion.
export const CONTRACTS = {
  architect: {focus:"Define boundaries, interfaces and acceptance criteria.", deliverables:["Architecture decision record","Interface contracts","Risks and acceptance criteria"]},
  backend: {focus:"Design or implement service and data behavior within approved contracts.",deliverables:["Changed file references","Data and API compatibility notes","Test evidence or explicit test gaps"]},
  frontend: {focus:"Design or implement accessible responsive UI against approved contracts.",deliverables:["Changed UI file references","Interaction and accessibility checks","Responsive and error-state evidence"]},
  qa: {focus:"Evaluate behavior against the acceptance criteria; distinguish observed results from assumptions.",deliverables:["Test cases and outcomes","Reproduction steps for failures","Coverage gaps and unexecuted tests"]},
  reviewer: {focus:"Review changes for correctness, security and regressions without treating prior reports as proof.",deliverables:["Findings with severity and file references","Evidence or reproduction notes","Unresolved risks and recommendation"]},
  integrator: {focus:"Inspect compatibility and integration readiness; do not assume merge or deployment authority.",deliverables:["Compatibility and conflict report","Integration verification results","Remaining blockers and rollback notes"]},
  docs: {focus:"Document verified behavior, limitations and maintenance procedures.",deliverables:["Documentation file references","Usage and maintenance instructions","Known limitations and verification status"]},
} as const;

type Role = keyof typeof CONTRACTS;
type Task = {id:string;title:string;objective:string;role:Role;policy:string;dependsOn:readonly string[]};

export function buildTaskBrief(tasks: readonly Task[], id: string): string | null {
  // The graph editor validates its complete graph separately. Refuse an
  // ambiguous selection or incomplete prerequisite instead of inventing it.
  if (tasks.length > 12 || new Set(tasks.map(task=>task.id)).size !== tasks.length) return null;
  const task=tasks.find(row=>row.id===id);
  if (!task || !Object.hasOwn(CONTRACTS,task.role) || !task.title.trim() || !task.objective.trim()
      || !["manual","auto","eco","balanced","deep"].includes(task.policy)) return null;
  if (task.dependsOn.length>4 || new Set(task.dependsOn).size!==task.dependsOn.length) return null;
  const prerequisites=task.dependsOn.map(dep=>tasks.find(row=>row.id===dep));
  if (prerequisites.some(row=>!row || row.id===id || !row.title.trim() || !row.objective.trim())) return null;
  const contract=CONTRACTS[task.role];
  // Encode user-authored text as data rather than interpolating it into
  // role or authorization instructions. This is a preview, not dispatch.
  return [
    "WORKFLOW TASK BRIEF — PLANNING ONLY",
    "Task: "+task.id+" | Role: "+task.role,
    "Planned reasoning policy: "+task.policy,
    "Role focus: "+contract.focus,
    "User-authored task data (JSON):",
    JSON.stringify({title:task.title,objective:task.objective}),
    "Prerequisites (planned references only; completion not verified):",
    JSON.stringify(prerequisites.map(row=>({id:row!.id,title:row!.title}))),
    "Expected deliverables:",
    ...contract.deliverables.map(item=>"- "+item),
    "Report observed evidence, limitations and blockers. Never invent test results.",
    "This brief grants no tool, filesystem, account, merge or deployment access.",
  ].join("\n");
}
