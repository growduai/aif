import { stream } from './api'

export async function ask(person:string, model:string, command:string,conversation:string|null=null) {
  if(!model) throw Error('请先在工作台配置并选择对话模型。')
  let raw=''
  await stream('people/'+person+'/chat',{conversation,model,message:'/work '+command},
    (_,reply)=>{raw=reply})
  let result
  try { result=JSON.parse(raw) } catch { throw Error('模型没有返回完整结果，请查看对话记录。') }
  if(result.error) throw Error(result.error)
  return result
}
export type Route={operation:string;provider:string;input:string;output:string}
export type Target={operation?:string;kind:string;input_from?:number;contains?:string[];json_keys?:string[];min_bytes?:number;fallback?:{below_bytes:number;from:number}}
export type Job={
  id:string;status:string;revision:number;actions:number;retries:number;cursor:number;reason?:string;task_id?:string;feedback?:boolean
  spec:{objective:string;targets:Target[];deadline?:number;max_actions:number;max_retries:number}
  plan:Route[];schedule?:{remaining:number;interval_seconds:number;next_due:number;after?:string}
  evidence:{operation:string;path:string;bytes:number;sha256:string;task:string}[]
  candidates:{id:string;path:string}[]
}
export type Board={
  jobs:Job[];agenda:{goal:string;reason:string;objective:string}[]
  health:{last_poll:number;polls:number;advanced:number;errors:number};running:boolean;error?:string
  lessons:{operations:string[];quality:number;first_pass:number;verified_goals:number;rated:number}[]
  experience:{provider:string;operation:string;verified:number;rejected:number}[]
}
export const label=(s:string)=>({
  pending:'待确认',planned:'已规划',blocked:'受阻',paused:'暂停中',completed:'已完成',cancelled:'已取消',
  running:'执行中',verifying:'验收中',waiting:'等待处理',failed:'失败',sleeping:'等待下轮',
  unassigned:'未安排',expired:'已逾期',due_soon:'即将到期',parent_cancelled:'前置已取消',needs_review:'需复核'
} as Record<string,string>)[s]||s
export const stamp=(seconds:number)=>seconds?new Date(seconds*1000).toLocaleString('zh-CN'):'暂无'

export function assignmentDraft(model=''){
  return {
    origin:null as [string,number]|null,objective:'',source:'',model,mode:model?'plan':'manual',
    operation:'text.word_count',advanced:false,
    targets:'[{"operation":"text.word_count","kind":"document","json_keys":["words"]}]'
  }
}
export type AssignmentDraft=ReturnType<typeof assignmentDraft>
export function hasAssignment(draft:AssignmentDraft){
  return !!(draft.objective.trim() || draft.source.trim() || draft.targets!==assignmentDraft().targets)
}
