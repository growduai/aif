<script setup lang="ts">

import { onMounted, ref } from 'vue'
import { api, explain, type Model } from './api'
import { ask } from './work'
const passed=ref(false), reusable=ref(false), sources=ref<string[]>([])
const props=defineProps<{person:string;models:Model[];reload:()=>Promise<void>}>()
const emit=defineEmits<{busy:[boolean]}>()
const busy=ref(false),error=ref(''),info=ref(''),project=ref(''),path=ref(''),content=ref(''),hash=ref('')
const mode=ref('project'),model=ref(''),name=ref(''),objective=ref(''),query=ref('')
const projects=ref<string[]>([]),files=ref<string[]>([]),diff=ref(''),snapshot=ref(''),report=ref('')
const matches=ref<{path:string;line:number;text:string}[]>([])
const url='people/'+props.person+'/code'
const call=(action:string,params:object={})=>api<any>(url,{action,...params})
async function run(fn:()=>Promise<void>){
  if(busy.value)return
  busy.value=true;emit('busy',true);error.value='';info.value=''
  try{await fn()}catch(e){error.value=explain(e)}
  finally{busy.value=false;emit('busy',false)}
}
function clear(){hash.value='';content.value='';diff.value='';info.value=''}
async function list(target=''){
  const rows=await call('list')
  projects.value=rows.items.map((i:{name:string})=>i.name)
  project.value=target||projects.value[0]||''
  path.value='';clear();description.value='';snapshot.value='';report.value='';files.value=[];matches.value=[]
  if(!project.value)return
  const entries=await call('list',{project:project.value})
  files.value=entries.items.filter((i:{directory:boolean})=>!i.directory).map((i:{name:string})=>i.name)
}
onMounted(()=>run(()=>list()))
async function read(file:string){
  let start=1, text='',sha=''
  do{
    const chunk=await call('read',{project:project.value,path:file,start_line:start})
    if(sha&&sha!==chunk.sha256)throw Error('文件已变化，请重新读取。')
    sha=chunk.sha256;text+=chunk.content;start=chunk.next_line
  }while(start)
  clear();path.value=file;content.value=text;hash.value=sha
}
async function save(){
  const params={project:project.value,path:path.value,content:content.value}
  const result=await call('diff',params)
  if(result.exists&&result.sha256!==hash.value)throw Error('请先读取最新文件，避免覆盖。')
  diff.value=result.diff
  if(!confirm('保存到当前人物的项目？'))return
  const saved=await call('write',{...params,sha256:hash.value||undefined})
  hash.value=saved.sha256;diff.value='';snapshot.value='';report.value=''
  if(!files.value.includes(path.value))files.value.push(path.value)
  info.value='已保存'
}
function displaySnapshot(s:any){
  snapshot.value=s.snapshot
  sources.value=Object.keys(s.files)
  reusable.value=s.reusable===true
  passed.value=s.tests?.ok===true
  report.value=s.tests?(passed.value?'测试通过':'测试未通过')+'\n'+s.tests.diagnostic:'此版本尚无测试记录'
}
async function mark(){
  if(!reusable.value&&!confirm('已核对源码及测试结果，标记此版本供后续工作参考？不会安装或运行代码。'))return
  displaySnapshot(await call(reusable.value?'withdraw_source':'approve_source',{project:project.value,confirm:snapshot.value}))
}
const description=ref('')
async function installText(){
  if(!confirm(`将「${project.value}」当前已确认的源码副本安装到本工作区？安装后默认禁用。启用并调用时，代码将以本机用户权限运行。只安装你已核对并信任的代码。`))return
  const installed=await call('install_text',{project:project.value,confirm:snapshot.value,description:description.value.trim()})
  info.value=`已安装 ${installed.id}（${installed.version}）。请在扩展管理启用，再为数字人加载。`
  description.value=''
  await props.reload()
}
async function snap(){
  snapshot.value='';report.value=''
  const s=await call('snapshot',{project:project.value})
  displaySnapshot(s)
}
async function test(){
  if(!confirm('在隔离副本运行此快照中的 Python 代码和单元测试？仅运行你信任的代码。'))return
  const result=await call('test',{project:project.value,confirm:snapshot.value})
  displaySnapshot(result)
}
async function generate(){
  const edit=['repair','revise'].includes(mode.value)
  if(!confirm(edit?'现有项目源码和必要的测试诊断将发送到所选模型。继续吗？':'将需求发送到所选模型，生成新项目。继续吗？'))return
  const command=[mode.value,name.value,edit?project.value:'',mode.value==='repair'?'':objective.value].filter(Boolean).join(' ')
  await ask(props.person,model.value,command)
  await props.reload()
  await list(name.value);name.value='';info.value='已生成新项目，请检查源码后再运行测试。'
}
</script>
<template>
<section class="pane code">
  <div class="row wrap"><h2>项目文件</h2><span class="spacer"></span><button :disabled="busy" @click="run(()=>list(project))">刷新</button></div>
  <p v-if="busy" role="status">正在处理…</p>
  <p v-if="error" role="alert">{{error}}</p><p v-if="info" role="status">{{info}}</p>
  <fieldset :disabled="busy">
    <label v-if="projects.length">当前项目<select :value="project" @change="run(()=>list(($event.target as HTMLSelectElement).value))"><option v-for="n in projects" :key="n">{{n}}</option></select></label>
    <details><summary>使用模型生成或修订 Python 项目</summary>
      <form @submit.prevent="run(generate)">
        <select aria-label="编程方式" v-model="mode"><option value="project">多文件项目与测试</option><option value="code">单文件草稿</option><option v-if="project" value="revise">基于当前项目修订</option><option v-if="project" value="repair">根据失败诊断修复</option></select>
        <select aria-label="编程模型" v-model="model" required><option value="">选择对话模型</option><option v-for="m in models" :key="m.id" :value="m.id">{{m.id}} · {{m.model}}</option></select>
        <label>新项目名<input required pattern="[A-Za-z0-9_]+" maxlength="64" v-model.trim="name"></label>
        <label v-if="mode!=='repair'">需求<textarea required rows="3" maxlength="3500" v-model.trim="objective"></textarea></label>
        <button class="primary">生成新项目</button>
      </form>
    </details>
    <details><summary>手动创建项目</summary>
      <form @submit.prevent="run(async()=>{await call('write',{project:name,path:'main.py',content:''});await list(name);await read('main.py');name=''})">
        <label>项目名称<input required pattern="[A-Za-z0-9_]+" maxlength="64" v-model.trim="name"></label><button :disabled="projects.includes(name)">创建空白 main.py</button>
      </form>
    </details>
    <template v-if="project">
      <form class="row" @submit.prevent="run(async()=>{matches=(await call('search',{project,query})).items;info='匹配 '+matches.length+' 条'})"><input aria-label="项目搜索" required v-model.trim="query" placeholder="查找代码"><button>搜索</button></form>
      <button v-for="m in matches" :key="m.path+m.line" @click="run(()=>read(m.path))">{{m.path}} · {{m.line}} {{m.text}}</button>
      <div class="row wrap"><button v-for="file in files" :key="file" :class="{primary:file===path}" @click="run(()=>read(file))">{{file}}</button></div>
      <label>文件相对路径<input v-model="path" @input="clear" placeholder="例如 test_main.py"></label>
      <div class="row wrap"><button :disabled="!path" @click="run(()=>read(path))">读取文件</button>
        <button :disabled="!path" @click="run(async()=>diff=(await call('diff',{project,path,content})).diff||'无差异')">查看差异</button>
        <button class="primary" :disabled="!path" @click="run(save)">保存文件</button>
        <button :disabled="!path.endsWith('.py')" @click="run(async()=>{const r=await call('check',{project,path});info=r.syntax_ok?'语法检查通过':r.diagnostic})">检查已保存源码</button>
      </div>
      <textarea aria-label="源码" spellcheck="false" rows="12" v-model="content" @input="diff=''"></textarea>
      <pre v-if="diff">{{diff}}</pre>
      <h3>隔离测试</h3>
      <small>只包含已保存的 Python 文件。请先查看快照，再确认执行。</small>
      <div class="row wrap"><button @click="run(snap)">检查快照</button><button :disabled="!snapshot" @click="run(test)">确认并运行测试</button></div>
      <template v-if="snapshot">
        <p>{{sources.length}} 个 Python 文件 · {{reusable?'已确认可复用':'尚未确认复用'}}</p>
        <ul><li v-for="file in sources" :key="file">{{file}}</li></ul>
        <pre>{{report}}</pre>
        <button v-if="passed" @click="run(mark)">{{reusable?'撤销复用标记':'确认此版本可复用'}}</button>
        <small>重新测试后需再次确认。此标记只供源码参考。</small>
        <details v-if="reusable">
          <summary>安装为文本转换扩展</summary>
          <p>仅支持 Unix 上独立的 main.py 和 test_main.py。入口 transform(text) 须返回文本。请核对源码，安装不会自动启用。撤销源码标记不影响已安装副本。</p>
          <label>能力说明<input maxlength="240" v-model="description" placeholder="说明输入、输出与适用范围"></label>
          <button :disabled="!description.trim()" @click="run(installText)">确认安装到工作区</button>
        </details>
        <details><summary>版本摘要</summary>{{snapshot}}</details>
      </template>
    </template>
  </fieldset>
</section>
</template>
<style scoped>
fieldset{border:none;padding:0;min-width:0}.wrap{flex-wrap:wrap}
label,form,details,.row,select{display:block;margin:12px 0}.row{display:flex}summary{cursor:pointer}
textarea,pre{font-family:monospace}pre,[role=status]{white-space:pre-wrap}.code{overflow-wrap:anywhere}
</style>
