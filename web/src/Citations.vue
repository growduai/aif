<script setup lang="ts">
import { computed,onMounted,ref } from 'vue'
import { api,explain,type Model } from './api'
import { ask } from './work'
const props=defineProps<{person:string;models:Model[]}>()
const emit=defineEmits<{busy:[boolean]}>()
type Doc={document_id:string;current_revision:number;rel_path:string}
type Entry={line:number;target:number|null;status:'moved'|'same'|'review'|'missing';citation:string;snippet:string|null}
type Report={document:string;revision:number;file:string;old_sha256:string;new_sha256:string;rows:Entry[]}
const docs=ref<Doc[]>([]),selected=ref(''),old=ref<File>(),current=ref<File>(),report=ref<Report>()
const model=ref(''),advice=ref(''),error=ref(''),busy=ref(false),seconds=ref(0)
const policy=ref('保留原版本'),baseline=ref(''),comparison=ref('')
const objective=ref('判断文章中的源码引用是否需要更新，给出依据和修改建议。')
const labels={same:'原位匹配',moved:'位置变化',review:'需人工核对',missing:'超出原文件'}
const base='people/'+props.person
const packet=computed(()=>report.value?JSON.stringify({policy:policy.value,baseline:baseline.value,comparison:comparison.value,objective:objective.value,document:report.value.document,revision:report.value.revision,file:report.value.file,rows:report.value.rows.slice(0,20)}):'')
type Finding={label:string;path:string;line:number;text:string|null;status:'matched'|'review'|'unavailable'}
type Audit={sections:{section:string;matched:number;total:number;pending:number}[];commit:string;rows:Finding[];scope:string}
const audit=ref<Audit>()
const matched=computed(()=>audit.value?.rows.filter(r=>r.status==='matched').length??0)
async function verify(){
  const doc=docs.value.find(d=>d.document_id===selected.value)
  if(!doc)return
  reset()
  busy.value=true
  emit('busy',true)
  try{
    audit.value=await api<Audit>(base+'/citations/verify',{document_id:doc.document_id,revision:doc.current_revision})
  }catch(e){error.value=explain(e)}
  finally{busy.value=false;emit('busy',false)}
}
function reset(){audit.value=undefined;report.value=undefined;advice.value='';error.value=''}
function choose(e:Event,first:boolean){
  reset()
  const f=(e.target as HTMLInputElement).files?.[0]
  if(first)old.value=f;else current.value=f
}
onMounted(async()=>{
  try{docs.value=await api<Doc[]>(base+'/documents')}catch(e){error.value=explain(e)}
})
async function compare(){
  reset()
  const doc=docs.value.find(d=>d.document_id===selected.value)
  const a=old.value,b=current.value
  if(!doc||!a||!b)return
  if(a.name!==b.name){error.value='请选择同名文件的两个版本。';return}
  if(Math.max(a.size,b.size)>1048576){error.value='每个文件最多 1 MiB。';return}
  busy.value=true;emit('busy',true)
  try{
    const decode=async(f:File)=>new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(await f.arrayBuffer())
    report.value=await api<Report>(base+'/citations',{document:selected.value,revision:doc.current_revision,file:a.name,old:await decode(a),new:await decode(b)})
  }catch(e){error.value=explain(e)}finally{busy.value=false;emit('busy',false)}
}
async function review(){
  if(!confirm('向 '+model.value+' 发送预览中的目标和摘录？材料与回复会保存在新对话中。'))return
  busy.value=true;emit('busy',true);error.value='';advice.value='';seconds.value=0
  const timer=window.setInterval(()=>seconds.value++,1000)
  try{advice.value=(await ask(props.person,model.value,'review '+packet.value)).advice}
  catch(e){error.value=explain(e)+'。本地结果仍可下载。'}
  finally{window.clearInterval(timer);busy.value=false;emit('busy',false)}
}
function downloadAudit(){
  save(audit.value,'sources.json')
}
function save(data:unknown,name:string){
  const link=document.createElement('a')
  link.href=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:'application/json'}))
  link.download=name
  link.click()
  setTimeout(()=>URL.revokeObjectURL(link.href),1000)
}
function download(){
  save({...report.value,policy:policy.value,baseline:baseline.value,comparison:comparison.value,objective:objective.value,model:advice.value?model.value:null,advice:advice.value},'review.json')
}
</script>
<template>
<fieldset :disabled="busy">
  <h3>引用复核</h3>
  <p>先在本机比对文档中的「文件名:行号」。只检查范围的起始行，三行上下文须在两版中都唯一。位置变化不代表原文有误。</p>
  <form @submit.prevent="compare">
    <label>知识库文档<select required v-model="selected" @change="reset"><option value="">请从已导入的文档中选择</option><option v-for="d in docs" :key="d.document_id" :value="d.document_id">{{d.rel_path}} · 版本 {{d.current_revision}}</option></select></label>
    <h4>核对文章原版</h4>
    <p>从已配置的本地 Git 仓库读取文中提交，检查表格第二列的 src/ 下 C 文件单行引用。无需上传文件或调用模型。</p>
    <button type="button" :disabled="!selected" @click="verify">核对源码表</button>
    <section v-if="audit" class="audit">
      <h4>{{audit.rows.length}} 条引用 · {{matched}} 条同名匹配 · {{audit.rows.length-matched}} 条待核</h4>
      <p v-for="s in audit.sections" :key="s.section">{{s.section||"文首"}} · 匹配 {{s.matched}} / {{s.total}} · 待核 {{s.pending}}</p>
      <p>提交 <code>{{audit.commit}}</code></p>
      <p>{{audit.scope}}</p>
      <button type="button" @click="downloadAudit">下载核验报告</button>
      <table><thead><tr><th>原文标签</th><th>核验结果</th><th>位置与原文</th></tr></thead>
      <tbody><tr v-for="(r,i) in audit.rows" :key="i"><td>{{r.label}}</td><td>{{r.status==='matched'?'同名匹配':r.status==='review'?'人工核对':'未读到该行'}}</td><td>{{r.path}}:{{r.line}}<br><code>{{r.text}}</code></td></tr></tbody></table>
    </section>
    <h4>手动比较两个版本</h4>
    <div class="files"><label>原文对应的源码<input required type="file" @change="choose($event,true)"></label>
    <label>待对照的新版源码<input required type="file" @change="choose($event,false)"></label></div>
    <div class="files">
      <label>原版标识（选填）<input v-model.trim="baseline" maxlength="100" placeholder="版本号或提交" @input="advice=''"></label>
      <label>新版标识（选填）<input v-model.trim="comparison" maxlength="100" placeholder="版本号或提交" @input="advice=''"></label>
    </div>
    <button class="primary">本地比对</button>
  </form>
  <p v-if="packet.length>15980" role="alert">片段超过对话长度，请下载报告后分段复核。</p>
  <p v-if="error" role="alert">{{error}}</p>
  <section v-if="report">
    <div class="row"><h3>{{report.file}} · {{report.rows.length}} 处引用</h3><span class="spacer"></span><button @click="download">下载报告</button></div>
    <p v-if="report.old_sha256===report.new_sha256">所选文件内容相同，请确认版本。</p>
    <label>编辑目的<select v-model="policy" @change="advice=''"><option>保留原版本</option><option>升级文章版本</option></select></label>
    <p role="status">{{policy==='保留原版本'?'原文继续引用原版，位置变化仅供参考。':'新行号只作迁移候选，请先核对上下文和范围终点。'}} 另有 {{report.rows.filter(r=>!r.target).length}} 处需要人工复核。</p>
    <table><thead><tr><th>原行</th><th>新行</th><th>结果</th><th>原版摘录</th></tr></thead>
      <tbody><tr v-for="r in report.rows" :key="r.line"><td>{{r.line}}</td><td>{{r.target??'—'}}</td><td>{{labels[r.status]}}</td><td><code>{{r.snippet}}</code></td></tr></tbody>
    </table>
    <label>审稿目标<input maxlength="500" v-model.trim="objective" @input="advice=''"></label>
    <details><summary>预览将发送的材料（最多前 20 处）</summary><pre>{{JSON.stringify(JSON.parse(packet),null,2)}}</pre></details>
    <div class="row"><select aria-label="审稿模型" v-model="model" @change="advice=''"><option value="">选择模型</option><option v-for="m in models" :key="m.id" :value="m.id">{{m.id}} · {{m.model}}</option></select>
    <button :disabled="!objective||!model||packet.length>15980" @click="review">生成审稿建议</button></div>
    <p v-if="busy">等待模型回复 · {{seconds}} 秒</p>
    <pre v-if="advice" class="advice">{{advice}}</pre>
  </section>
</fieldset>
</template>
<style scoped>
fieldset{border:none;padding:0;min-width:0}
.files{display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:14px}
label,details,.row{margin:14px 0}table{width:100%;text-align:left;border-collapse:collapse;font-size:14px}
td,th{border-bottom:1px solid var(--line);padding:8px 5px}td:nth-child(-n+3){white-space:nowrap}
pre{white-space:pre-wrap;overflow-wrap:anywhere;max-height:420px;overflow:auto}.advice{font:inherit;line-height:1.8}
.audit{overflow-wrap:anywhere}.audit td{white-space:normal;vertical-align:top}.audit table{table-layout:fixed}.audit th:last-child{width:55%}
</style>
