<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, date, explain } from './api'
const props = defineProps<{person:string}>()
const emit = defineEmits<{busy:[value:boolean]}>()
const base = 'people/' + props.person + '/'
const sections = {documents:'知识库', memories:'长期记忆', growth:'学习记录'}
type Panel = keyof typeof sections
type Entry = {content:string;category:string}
type Memories = {pending:(Entry & {candidate_id:string; created_at:string})[];active:(Entry & {memory_id:string})[]}
const panel = defineModel<Panel>('panel',{default:'documents'})
const busy = ref(false), error = ref(''), notice = ref('')
const docs = ref<{document_id:string;rel_path:string;current_revision:number}[]>([])
const hits = ref<{source_id:string;chunk_id:string;text:string;heading_path:string}[]>([])
const query = ref(''), content = ref(''), category = ref('preference')
const memories = ref<Memories>({pending:[],active:[]})
const history = ref<{skills:[string,string,string,string,string|null][];activities:[string,string,string][]}>({skills:[],activities:[]})
const labels:Record<string,string> = {fact:'事实',preference:'偏好',rule:'规则',planned:'计划中',in_progress:'学习中',applied:'已应用',rejected:'已退回',cancelled:'已取消',learning:'学习中',practicing:'练习中',mastered:'已掌握',paused:'已暂停'}
async function run(fn:()=>Promise<void>) {
  if (busy.value) return
  error.value = notice.value = ''
  busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) }
  finally { busy.value = false; emit('busy',false) }
}
function open(key:Panel) {
  panel.value = key
  run(async ()=>{
    if(key==='documents') docs.value = await api(base+key)
    if(key==='memories') memories.value = await api(base+key)
    if(key==='growth') {
      history.value = await api(base+key)
      docs.value = await api(base+'documents')
    }
  })
}
const name = ref(''), goal = ref('')
const inputs = ref<Record<string,{doc:string;required:string}>>({})
type Report = {verdict:string;failures:string[];eval_run_id:string;doc:string}
const reports = ref<Record<string,Report>>({})
function learn(action:string,skill='') {
  const form = inputs.value[skill]
  const report = reports.value[skill]
  if(action==='master' && !window.confirm('已人工核对文档质量，确认掌握这项技能？')) return
  run(async ()=>{
    const result = await api<Report>(base+'growth',{action,skill,name:name.value,goal:goal.value,
      document:form?.doc, required:form?.required || '',run:report?.eval_run_id,confirm:action==='master'})
    if(action==='start') name.value = goal.value = ''
    if(action==='evaluate') reports.value[skill] = {...result,doc:form.doc}
    history.value = await api(base+'growth')
  })
}
function begin(skill:string) {
  inputs.value[skill] = {doc:'',required:''}
  delete reports.value[skill]
}
onMounted(()=>open(panel.value))
function upload(event:Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  run(async ()=>{
    if(file.size>2000000) throw Error('请选择不超过 2 MB 的文件。')
    const content = new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())
    const result = await api<{chunks:number}>(base+'documents',{name:file.name,content})
    hits.value = []
    docs.value = await api(base+'documents')
    notice.value = '已导入 '+file.name+'，建立 '+result.chunks+' 个检索片段。'
  })
}
function search(){
  run(async ()=>{
    hits.value = []
    hits.value = await api(base+'documents/search',{query:query.value})
    notice.value = hits.value.length ? '显示前 '+hits.value.length+' 个匹配片段' : '没有匹配片段，请换一个关键词。'
  })
}
function decide(payload:Record<string,string>){
  if(payload.action==='expire' && !window.confirm('停止在后续对话中使用这条记忆？历史记录仍会保留。')) return
  run(async ()=>{
    await api(base+'memories',payload)
    if(payload.action==='propose') content.value = ''
    memories.value = await api(base+'memories')
    notice.value = payload.action==='propose'?'已加入待确认列表。':'记忆已更新。'
  })
}
</script>
<template>
<section class="pane growth">
  <div class="row wrap"><button v-for="(label,k) in sections" :key="k" :class="{primary:panel===k}" :disabled="busy" @click="open(k)">{{ label }}</button></div>
  <p v-if="error" role="alert">{{ error }}</p><p v-if="notice" role="status">{{ notice }}</p>
  <fieldset :disabled="busy">
    <template v-if="panel==='documents'">
      <h3>人物资料 · {{ docs.length }}</h3>
      <label>导入 UTF-8 文档副本 · Markdown 或 TXT，最多 50 万字<input type="file" accept=".md,.txt" @change="upload"></label>
      <form class="row" @submit.prevent="search"><input aria-label="搜索知识库" v-model.trim="query" placeholder="输入关键词查找原文" maxlength="200"><button :disabled="!query">搜索</button></form>
      <article v-for="h in hits" :key="h.source_id+h.chunk_id"><small>{{ docs.find(d=>d.document_id===h.source_id)?.rel_path || h.source_id }} · {{ h.heading_path }}</small>{{ h.text }}</article>
      <details v-if="docs.length" open><summary>文档列表</summary><article v-for="d in docs" :key="d.document_id">{{ d.rel_path }} · 版本 {{ d.current_revision }}</article></details>
    </template>
    <template v-else-if="panel==='memories'">
      <h3>记录一条事实或偏好</h3>
      <form @submit.prevent="decide({action:'propose',category,content})">
        <textarea aria-label="记忆内容" v-model.trim="content" maxlength="2000" placeholder="例如，讲解数据库概念时先给出实例"></textarea>
        <div class="row"><select aria-label="类别" v-model="category"><option value="preference">偏好</option><option value="fact">事实</option></select><button :disabled="!content">加入待确认</button></div>
      </form>
      <h3>待确认 · {{ memories.pending.length }}</h3>
      <article v-for="m in memories.pending" :key="m.candidate_id">
        <small>{{ labels[m.category] }} · {{ date(m.created_at) }}</small>{{ m.content }}
        <div class="row"><button v-if="m.category!=='rule'" @click="decide({action:'accept',candidate:m.candidate_id})">确认记住</button><small v-else>请通过学习评估流程确认规则</small><button @click="decide({action:'reject',candidate:m.candidate_id})">退回</button></div>
      </article>
      <h3>生效中 · 最多显示 100 条</h3>
      <article v-for="m in memories.active" :key="m.memory_id"><small>{{ labels[m.category] }}</small>{{ m.content }}<button @click="decide({action:'expire',memory:m.memory_id})">停止使用</button></article>
    </template>
    <template v-else>
      <h3>新建学习目标</h3>
      <form @submit.prevent="learn('start')">
        <label>技能名称<input required maxlength="80" v-model.trim="name" placeholder="例如，整理会议纪要"></label>
        <label>学习目标<textarea required maxlength="500" v-model.trim="goal" placeholder="例如，列出决策、负责人和截止日期"></textarea></label>
        <button class="primary" :disabled="!name || !goal">开始学习</button>
      </form>
      <h3>已掌握 {{ history.skills.filter(s=>s[1]==='mastered').length }} / {{ history.skills.length }} 项技能</h3>
      <article v-for="([title,state,id,target,suite]) in history.skills" :key="id">
        <strong>{{ title }} · {{ labels[state] || state }}</strong><p>{{ target }}</p>
        <button v-if="state==='learning'" @click="learn('practice',id)">开始练习</button>
        <template v-if="state==='practicing'">
          <small v-if="!docs.length">请先到知识库导入练习成果。</small>
          <button v-else-if="!inputs[id]" @click="begin(id)">评测练习成果</button>
          <form v-else @submit.prevent="learn('evaluate',id)">
            <label>选择练习成果<select required v-model="inputs[id].doc" @change="delete reports[id]">
              <option disabled value="">请选择文档</option>
              <option v-for="d in docs" :key="d.document_id" :value="d.document_id">{{ d.rel_path }} · {{ d.document_id.slice(-6) }}</option>
            </select></label>
            <label v-if="!suite">必须包含的文字，每行一项，首次评测后固定<textarea required maxlength="500" v-model.trim="inputs[id].required"></textarea></label>
            <small v-else>沿用首次绑定的评测标准。</small>
            <button>运行评测</button>
            <div v-if="reports[id]" role="status">
              <p v-if="reports[id].verdict==='pass'">检查通过。请人工核实实际内容是否符合学习目标。</p>
              <p v-else>检查未通过。{{ reports[id].failures.join('；') }}</p>
              <button type="button" class="primary" v-if="reports[id].verdict==='pass' && reports[id].doc===inputs[id].doc" @click="learn('master',id)">确认掌握</button>
            </div>
          </form>
        </template>
      </article>
      <h3>最近学习记录</h3><p v-if="!history.activities.length">尚未记录学习活动。</p>
      <article v-for="([goal,status,time],i) in history.activities" :key="i"><small>{{ date(time) }} · {{ labels[status] || status }}</small>{{ goal }}</article>
    </template>
  </fieldset>
</section>
</template>
<style scoped>
fieldset{border:0;padding:0;min-width:0}
h3,form,details{margin:22px 0 12px}
article{border-bottom:1px solid var(--line);padding:14px 0;overflow-wrap:anywhere;white-space:pre-wrap}
article small{margin-bottom:6px}
article button{margin-top:10px}
</style>
