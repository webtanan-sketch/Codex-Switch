// A local declarative plan, not a scheduler or an execution grant.
export const ROLES = ["architect", "backend", "frontend", "qa", "reviewer", "integrator", "docs"] as const;
export type AgentRole = typeof ROLES[number];
export const POLICIES = ["manual", "auto", "eco", "balanced", "deep"] as const;
export type AgentPolicy = typeof POLICIES[number];
export type WorkflowTask = {
  id: string; title: string; objective: string; role: AgentRole;
  policy: AgentPolicy; dependsOn: string[];
};
export const MAX_TASKS = 12;
export const MAX_DEPENDENCIES = 4;
export const MAX_DEPTH = 8;
export const MAX_TITLE = 100;
export const MAX_OBJECTIVE = 1000;
export const ROLE_POLICY: Record<AgentRole, AgentPolicy> = {
  architect: "deep", backend: "balanced", frontend: "balanced", qa: "balanced",
  reviewer: "deep", integrator: "deep", docs: "eco",
};
export type GraphProblem = "capacity" | "invalid-task" | "duplicate-id" | "dependency-limit" | "unknown-dependency" | "cycle" | "depth";
export type GraphAnalysis = {ok: true; stages: string[][]; edges: number; incomplete: string[]}
  | {ok: false; problem: GraphProblem};

// Kahn layers in input order. Layers are dependency levels, not concurrent run slots.
export function analyzeWorkflow(tasks: readonly WorkflowTask[]): GraphAnalysis {
  if (tasks.length > MAX_TASKS) return {ok:false,problem:"capacity"};
  const ids = new Set<string>();
  for (const task of tasks) {
    if (!/^task-[1-9][0-9]{0,3}$/.test(task.id) || !ROLES.includes(task.role)
      || !POLICIES.includes(task.policy) || task.title.length > MAX_TITLE
      || task.objective.length > MAX_OBJECTIVE) return {ok:false,problem:"invalid-task"};
    if (ids.has(task.id)) return {ok:false,problem:"duplicate-id"};
    ids.add(task.id);
  }
  let edges = 0;
  const outgoing = new Map<string,number>();
  for (const task of tasks) {
    if (task.dependsOn.length > MAX_DEPENDENCIES || new Set(task.dependsOn).size !== task.dependsOn.length)
      return {ok:false,problem:"dependency-limit"};
    for (const dependency of task.dependsOn) {
      if (!ids.has(dependency)) return {ok:false,problem:"unknown-dependency"};
      if (dependency === task.id) return {ok:false,problem:"cycle"};
      const count = (outgoing.get(dependency) ?? 0) + 1;
      if (count > MAX_DEPENDENCIES) return {ok:false,problem:"dependency-limit"};
      outgoing.set(dependency,count);
      edges++;
    }
  }
  const completed = new Set<string>();
  const stages: string[][] = [];
  while (completed.size < tasks.length) {
    const stage = tasks.filter(task=>!completed.has(task.id) && task.dependsOn.every(id=>completed.has(id))).map(task=>task.id);
    if (!stage.length) return {ok:false,problem:"cycle"};
    stages.push(stage);
    stage.forEach(id=>completed.add(id));
  }
  if (stages.length > MAX_DEPTH) return {ok:false,problem:"depth"};
  return {ok:true,stages,edges,incomplete:tasks.filter(task=>!task.title.trim() || !task.objective.trim()).map(task=>task.id)};
}

export function setDependency(tasks: readonly WorkflowTask[], taskId: string, dependencyId: string, enabled: boolean) {
  if (!tasks.some(task=>task.id===taskId) || !tasks.some(task=>task.id===dependencyId))
    return {ok:false,problem:"unknown-dependency"} as const;
  const next=tasks.map(task=>task.id!==taskId ? task : {...task,
    dependsOn:enabled ? [...new Set([...task.dependsOn,dependencyId])] : task.dependsOn.filter(id=>id!==dependencyId)});
  const analysis=analyzeWorkflow(next);
  return analysis.ok ? {ok:true,tasks:next} as const : analysis;
}

export function removeTask(tasks: readonly WorkflowTask[], id: string): WorkflowTask[] {
  return tasks.filter(task=>task.id!==id).map(task=>({...task,dependsOn:task.dependsOn.filter(dep=>dep!==id)}));
}

export function createTask(tasks: readonly WorkflowTask[], role: AgentRole): WorkflowTask | null {
  if (tasks.length >= MAX_TASKS || !ROLES.includes(role)) return null;
  const ids=new Set(tasks.map(task=>task.id));
  let n=1;
  while (ids.has(`task-${n}`)) n++;
  return {id:`task-${n}`,role,policy:ROLE_POLICY[role],title:"",objective:"",dependsOn:[]};
}

export function starterWorkflow(): WorkflowTask[] {
  const rows: {role: AgentRole; dependsOn: string[]}[] = [
    {role:"architect",dependsOn:[]},
    {role:"backend",dependsOn:["task-1"]},
    {role:"frontend",dependsOn:["task-1"]},
    {role:"qa",dependsOn:["task-2","task-3"]},
    {role:"reviewer",dependsOn:["task-4"]},
    {role:"integrator",dependsOn:["task-5"]},
  ];
  return rows.map(({role,dependsOn},i)=>({id:`task-${i+1}`,role,policy:ROLE_POLICY[role],title:"",objective:"",dependsOn}));
}
