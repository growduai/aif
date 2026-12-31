<script setup lang="ts">
import {taskName} from './readable'
import { computed, onMounted, onBeforeUnmount, ref, watch, toRefs } from 'vue'
import { Plus, ChevronRight, ArrowRight, RefreshCw, ClipboardCheck, FileText, Target, Clapperboard, Search, CircleAlert } from 'lucide-vue-next'
import { api, date, explain, stateLabel, type TaskDetail } from './api'
import { label, hasAssignment, type AssignmentDraft, type Board } from './work'
import TaskView from './TaskDetail.vue'

const props=defineProps<{person:string;name:string;draft:AssignmentDraft;inbox:{filter:string;query:string;limit:number}}>()
const emit=defineEmits<{conversation:[id:string];go:[page:string,key?:string];busy:[boolean];improve:[page:string,id:string,title:string]}>()
const task=defineModel<string>('task',{required:true})
type Row=Pick<TaskDetail['task'],'task_id'|'title'|'state'> & {created_at?:string;review_status?:string;conversation?:string}
function start(page:string){
  emit('go',page,page==='目标'?'new':undefined)
}

const base='people/'+props.person
const rows=ref<Row[]>([]),board=ref<Board>(),error=ref(''),loading=ref(false)
const filters=['全部','待确认','待审核','已退回','需处理','进行中','已完成']
const {filter,query,limit}=toRefs(props.inbox)
function returned(row:Row){return row.state==='ReviewRequired'&&row.review_status==='returned'}
function group(row:Row){
  if(returned(row))return '已退回'
  return ['Failed','Paused','NeedsHuman'].includes(row.state)?'需处理':stateLabel(row.state)
}
const count=(key:string)=>rows.value.filter(r=>group(r)===key).length
const priority=computed(()=>rows.value.find(r=>rank(r)===0)||rows.value.find(r=>rank(r)===1)||rows.value.find(r=>rank(r)===2))
const highlight=computed(()=>!query.value.trim()&&filter.value==='全部'?priority.value:undefined)
const visible=computed(()=>rows.value.filter(r=>r!==highlight.value && (filter.value==='全部'||group(r)===filter.value)&&(r.title+' '+taskName(r.title)).toLowerCase().includes(query.value.trim().toLowerCase())).sort((a,b)=>rank(a)-rank(b)))
const stamp=(r:Row)=>r.created_at?date(r.created_at):'#'+r.task_id.slice(-6)
function rank(r:Row){return ({待审核:0,需处理:1,已退回:1,待确认:2,进行中:3} as Record<string,number>)[group(r)]??3}
const goals=computed(()=>board.value?.jobs.filter(g=>!['completed','cancelled'].includes(g.status))||[])
async function load(){
  if(loading.value)return
  loading.value=true
  const [tasks,work]=await Promise.allSettled([api<Row[]>(base+'/tasks'),api<Board>(base+'/work')])
  error.value=''
  if(tasks.status==='fulfilled')rows.value=tasks.value
  else error.value=explain(tasks.reason)
  if(work.status==='fulfilled')board.value=work.value
  else error.value+=' '+explain(work.reason)
  loading.value=false
}
watch(task,()=>window.scrollTo(0,0))
let timer:number
onMounted(()=>{
  load()
  timer=window.setInterval(()=>{if(!task.value&&!document.hidden)load()},30000)
})
onBeforeUnmount(()=>window.clearInterval(timer))
</script>
<template>
<section class="inner desk">
  <div class="surface" v-if="task">
    <TaskView @conversation="emit('conversation',$event)" :key="task" :person="person" :task="task" @close="task='';load()" @open="task=$event" @changed="load" @busy="emit('busy',$event)" @improve="(page,id,title)=>emit('improve',page,id,title)"/>
  </div>
  <template v-else>
    <div class="inner-head mast">
      <h1>工作记录</h1>
      <button @click="start('制作')"><Clapperboard/>制作作品</button>
    </div>
    <button v-if="hasAssignment(draft)" class="draft-link" @click="start('目标')">
      <FileText/><span>{{draft.objective||'未命名工作'}}</span>继续填写<ArrowRight/>
    </button>
    <p v-if="error" role="alert">{{error}}</p>
    <div class="focus-task" v-if="highlight">
      <div class="row"><span class="signal"/>{{group(highlight)}}<span class="focus-time">{{stamp(highlight)}}</span></div>
      <h2>{{taskName(highlight.title)||'未命名任务'}}</h2>
      <button class="primary" @click="task=highlight.task_id">{{rank(highlight)===0?'审核成果':rank(highlight)===2?'核对方案':returned(highlight)?'查看退回意见':'查看原因'}}<ArrowRight/></button>
    </div>
    <div v-else-if="!loading && !error && !rows.length && !goals.length" class="focus-task">
      <h2>从第一件工作开始</h2>
      <p>告诉 {{name}} 你想得到什么成果，再一起确认执行计划。</p>
      <button class="primary" @click="emit('conversation','')">开始对话<ArrowRight/></button>
    </div>
    <div class="desk-body">
      <section>
        <div class="row queue-head"><h3>任务与成果</h3><span class="spacer"/>
          <label class="search"><Search/><input type="search" aria-label="搜索任务" v-model="query" placeholder="搜索任务"></label>
          <button class="plain" :disabled="loading" aria-label="刷新工作台" @click="load"><RefreshCw/></button>
        </div>
        <div class="queue-tabs">
          <button v-for="key in filters" :key="key" :aria-pressed="filter===key" @click="filter=key;limit=8">{{key}}<b v-if="key!=='全部'&&count(key)">{{count(key)}}</b></button>
        </div>
        <div class="queue">
          <div class="work-entry" v-for="r in visible.slice(0,limit)" :key="r.task_id">
          <button class="entry" @click="task=r.task_id">
            <span class="glyph" :class="rank(r)===1?'rose':rank(r)===0?'orange':'blue'"><ClipboardCheck v-if="rank(r)===0"/><CircleAlert v-else-if="rank(r)===1"/><FileText v-else/></span>
            <span class="name">{{taskName(r.title)||'未命名任务'}}<small>{{stamp(r)}}</small></span>
            <span class="status" :class="'s'+rank(r)">{{returned(r)?'已退回':stateLabel(r.state)}}</span><ChevronRight/>
          </button>
          <button v-if="r.conversation" class="plain origin-link" @click="emit('conversation',r.conversation)">回到对话</button>
          </div>
        </div>
        <p class="empty-list" v-if="!visible.length&&!error">{{loading?'正在读取任务…':highlight?'暂无其他任务。':rows.length?'没有符合条件的任务。':'任务进度和交付成果将在这里显示。'}}</p>
        <button v-if="!visible.length && !loading && (query || filter!=='全部')" class="plain" @click="query='';filter='全部'">清除筛选</button>
        <button class="plain" v-if="visible.length>limit" @click="limit+=8">显示更多任务</button>
      </section>
      <section class="objectives">
        <div class="row queue-head"><h3>工作目标</h3><span class="spacer"/><button class="plain" @click="emit('go','目标')">全部<ChevronRight/></button></div>
        <template v-if="board">
          <button class="objective" v-for="g in goals.slice(0,4)" :key="g.id" @click="emit('go','目标',g.id)">
            <span class="row"><Target/>{{label(g.status)}}<span class="spacer"/><ChevronRight/></span>
            <strong>{{g.spec.objective}}</strong>
            <small v-if="g.spec.targets.length">已验收 {{g.cursor}} / {{g.spec.targets.length}} 步</small>
            <progress v-if="g.spec.targets.length" :value="g.cursor" :max="g.spec.targets.length"/>
          </button>
          <p v-if="!goals.length">暂无进行中的目标。</p>
          <button class="plain" @click="start('目标')"><Plus/>添加目标</button>
        </template>
      </section>
    </div>
  </template>
</section>
</template>
<style scoped>
.draft-link{width:100%;margin:0 0 18px;padding:12px 16px;background:#f6f9f8;color:var(--green)}
.draft-link span{flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;text-align:left;color:#38564e}
.mast h1{font-size:27px;letter-spacing:-.03em}
.focus-task{padding:26px 32px;border-radius:18px;background:linear-gradient(90deg,#e1f2ec 10%,#e1f2ec 44%,transparent 90%),url(../art/hills.svg) right center/70% 100% no-repeat,#e1f2ec;color:#163f35;margin-bottom:34px}
.focus-task .row{font-size:13px;font-weight:600;color:#19634e}
.signal{width:8px;height:8px;border-radius:50%;background:#15815e;box-shadow:0 0 0 4px #20856317;margin-left:3px}
.focus-time{font-weight:400;opacity:.8}
.focus-task h2{max-width:68%;margin:12px 0;font-size:25px;letter-spacing:-.03em}
.focus-task button{margin-top:20px}
.desk-body{display:grid;grid-template-columns:minmax(0,2.15fr) minmax(232px,1fr);gap:clamp(26px,4vw,60px)}
.queue-head{min-height:44px;margin-bottom:14px}
.queue-head h3{font-size:18px}
.queue-head .plain{gap:4px}
.queue-head .search{width:min(42%,178px)}
.queue-head input{font-size:13px;background:#f7f9f8;border-color:transparent}
.queue-tabs{display:flex;border-bottom:1px solid var(--line);gap:clamp(12px,1.6vw,26px);flex-wrap:wrap}
.queue-tabs button{font-size:14px;font-weight:450;border:0;border-bottom:2px solid transparent;border-radius:0;padding:8px 0 11px;gap:5px;color:var(--muted)}
.queue-tabs button[aria-pressed=true]{border-color:var(--green);color:var(--green);font-weight:650}
.queue-tabs b{background:#edf1ef;font-size:11px;min-width:18px;border-radius:6px}
.entry{width:100%;background:none;border:none;border-bottom:1px solid var(--line);border-radius:0;padding:17px 4px;text-align:left;gap:14px}
.entry .name{flex:1;min-width:0;overflow-wrap:anywhere;line-height:1.6;font-size:15px}
.entry>svg,.objective .row>svg:last-child{color:#91a39a;width:15px}
.name small{margin-top:4px;font-weight:400;font-size:12px}
.status{font-size:13px;color:#506a61}
.s0{color:#97601c}.s1{color:#a04c39}
.objective{display:grid;grid-template-columns:minmax(0,1fr);padding:18px;margin:0 0 10px;width:100%;border-radius:14px;text-align:left;gap:12px}
.objective .row{color:var(--green);font-size:13px}
.objective strong{font-weight:550;line-height:1.7}
.objective progress{height:5px}
.empty-list,.objectives p{padding:22px 0}
.desk :deep(.task){border:none;margin:0;padding:0;overflow-wrap:anywhere}
dialog h2{font-size:19px}
@media(max-width:980px){.desk-body{grid-template-columns:minmax(0,1fr)}}
@media(max-width:600px){
 .mast h1{font-size:21px;max-width:60%}
 .focus-task{padding:20px;margin-bottom:22px;background-size:auto,auto 100%;background-position:center,66% center}
 .focus-task h2{max-width:95%;font-size:20px}
 .queue-head h3{font-size:16px}.queue .entry{gap:9px;padding:14px 0}.queue .entry>svg{display:none}
 .entry .name{font-size:14px}.queue-tabs{gap:8px;justify-content:space-between}.queue-tabs button{font-size:13px}
 .queue-tabs b{display:none}.queue-head .search{width:41%}
}
</style>
