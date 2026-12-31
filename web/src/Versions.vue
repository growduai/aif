<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { History, GitBranch, ArrowRight } from 'lucide-vue-next'
import { api, date, explain, type Detail } from './api'
const props = defineProps<{detail:Detail; dirty:boolean;locked:boolean}>()
const emit = defineEmits<{busy:[value:boolean];changed:[]}>()
const path = 'people/' + props.detail.person.person_id + '/versions'
const head = computed(()=>props.detail.commits[0]?.commit_id)
const current = computed(()=>props.detail.person.current_branch)
const branches = ref<string[]>([]), branch = ref(current.value), name = ref('')
const source=ref('')
const from = ref(''), to = ref(''), busy = ref(false), message = ref(''), error = ref('')
const changes = ref<[string,string][]>()
const labels:Record<string,string> = {added:'新增',removed:'移除',modified:'修改'}
const types:Record<string,string> = {knowledge:'知识',documents:'文档',skills:'技能',persona:'人格',presentation:'媒体绑定',memories:'记忆'}
watch([head,current],()=>{
  from.value = head.value || ''
  source.value=from.value
  to.value = props.detail.commits[1]?.commit_id || from.value
  branch.value = current.value
  changes.value = undefined
},{immediate:true})
watch([from,to],()=>{changes.value=undefined})
async function run(action:string) {
  if (busy.value) return
  error.value = message.value = ''
  if (action==='restore' && !window.confirm('将当前人物恢复到所选版本并新增一条提交。当前版本独有的内容可能被移除。确认恢复？')) return
  if (action==='checkout' && !window.confirm('切换后保留当前人物内容，下一次保存写入新分支。继续？')) return
  busy.value=true; emit('busy',true)
  try {
    if(action==='diff') {
      changes.value=await api(path,{action,from:from.value,to:to.value})
      return
    }
    if(action!=='list'){
      await api(path,{action,name:action==='create'?name.value:branch.value,from:source.value,target:to.value,branch:current.value,head:head.value,confirm:action==='restore'})
      message.value=action==='create'?'已新建分支，当前分支未切换。':action==='restore'?'恢复成功，原版本仍可查看。':'已切换分支，人物内容保持不变。'
      name.value=''
      if(action!=='create') emit('changed')
    }
    branches.value=await api(path)
  } catch(e){error.value=explain(e)} finally {busy.value=false;emit('busy',false)}
}
onMounted(()=>run('list'))
const comparison=ref<HTMLDetailsElement>()
function compare(id:string){
  from.value=head.value||''
  to.value=id
  if(comparison.value){
    comparison.value.open=true
    comparison.value.scrollIntoView({block:'nearest'})
  }
  run('diff')
}
</script>
<template>
  <fieldset class="split" :disabled="busy||locked">
    <div class="surface">
      <div class="inner-title"><History/><h3>保存历史</h3><span class="pill">{{detail.commits.length}} 个版本</span></div>
      <p v-if="!head">保存第一个版本后，可在这里查看历史。</p>
      <ol>
        <li v-for="c in detail.commits" :key="c.commit_id">
          <div class="row"><strong>{{c.message}}</strong>
            <span class="pill ok" v-if="c.commit_id===head">最新保存</span>
            <button class="plain" v-else @click="compare(c.commit_id)">与最新比较</button>
          </div>
          <small>{{date(c.committed_at)}} · {{c.commit_id.slice(7,15)}}</small>
        </li>
      </ol>
    </div>
    <div class="flow">
      <details v-if="detail.commits.length>1" ref="comparison" class="surface">
        <summary>比较与恢复</summary>
        <div class="flow">
          <label>起点<select v-model="from"><option v-for="c in detail.commits" :key="c.commit_id" :value="c.commit_id">{{c.message}} · {{c.commit_id.slice(7,15)}}</option></select></label>
          <label>目标<select v-model="to"><option v-for="c in detail.commits" :key="c.commit_id" :value="c.commit_id">{{c.message}} · {{c.commit_id.slice(7,15)}}</option></select></label>
          <button :disabled="from===to" @click="run('diff')">查看变化<ArrowRight/></button>
          <div class="flow" v-if="changes" aria-live="polite">
            <p>{{changes.length?'从起点到目标有 '+changes.length+' 处变化':'两个版本内容一致'}}</p>
            <div v-for="[key,kind] in changes" :key="key"><span class="pill">{{labels[kind]||kind}}</span> {{types[key.split('/')[0]]}}<small>{{key}}</small></div>
            <template v-if="changes.length && from===head">
              <p class="sub">{{dirty?'请先处理尚未发布的人格草稿。':'恢复会新增版本，保留原有历史。建议先备份工作区。'}}</p>
              <button :disabled="dirty" @click="run('restore')">恢复到目标版本</button>
            </template>
          </div>
        </div>
      </details>
      <details class="surface" v-if="head || branches.length>1">
        <summary>管理分支</summary>
        <div class="flow" v-if="branches.length>1">
          <label>保存位置<select v-model="branch"><option v-for="b in branches" :key="b">{{b}}</option></select></label>
          <small>切换仅改变保存位置，保留当前人物内容。</small>
          <button :disabled="branch===current" @click="run('checkout')">切换分支</button>
        </div>
        <form class="flow" v-if="head" @submit.prevent="run('create')">
          <label>基于版本<select v-model="source"><option v-for="c in detail.commits" :key="c.commit_id" :value="c.commit_id">{{c.message}} · {{c.commit_id.slice(7,15)}}</option></select></label>
          <label>分支名<input v-model.trim="name" placeholder="例如 trial-1" required maxlength="64" pattern="[a-zA-Z0-9_\-]+"></label>
          <button :disabled="!name"><GitBranch/>新建分支</button>
        </form>
      </details>
      <p v-if="error" role="alert">{{error}}</p><p v-if="message" role="status">{{message}}</p>
    </div>
  </fieldset>
</template>
<style scoped>
fieldset{border:0;padding:0;margin:18px 0;min-width:0;overflow-wrap:anywhere}
ol{list-style:none;padding:0;margin:18px 0 0 6px}
li{position:relative;border-left:2px solid var(--line);padding:0 0 22px 18px}
li:before{content:'';position:absolute;left:-6px;top:8px;width:10px;height:10px;background:#aac6ba;border-radius:50%}
li:first-child:before{background:var(--green);box-shadow:0 0 0 4px #e2f4ed}
li:last-child{border-color:transparent;padding-bottom:0}
strong{flex:1 1 150px;font-size:15px}
small{margin-top:4px}
form{margin-top:14px}
select{max-width:100%;text-overflow:ellipsis}
label{min-width:0}
</style>
