<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { api, explain, type Detail } from './api'
const props = defineProps<{detail:Detail; dirty:boolean}>()
const emit = defineEmits<{busy:[value:boolean];changed:[]}>()
const path = 'people/' + props.detail.person.person_id + '/versions'
const head = computed(()=>props.detail.commits[0]?.commit_id)
const current = computed(()=>props.detail.person.current_branch)
const branches = ref<string[]>([]), branch = ref(current.value), name = ref('')
const from = ref(''), to = ref(''), busy = ref(false), message = ref(''), error = ref('')
const changes = ref<[string,string][]>()
const labels:Record<string,string> = {added:'新增',removed:'移除',modified:'修改'}
const types:Record<string,string> = {knowledge:'知识',documents:'文档',skills:'技能',persona:'人格',presentation:'媒体绑定',memories:'记忆'}
watch([head,current],()=>{
  from.value = head.value || ''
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
      await api(path,{action,name:action==='create'?name.value:branch.value,from:to.value,target:to.value,branch:current.value,head:head.value,confirm:action==='restore'})
      message.value=action==='create'?'已新建分支，当前分支未切换。':action==='restore'?'恢复成功，原版本仍可查看。':'已切换分支，人物内容保持不变。'
      name.value=''
      if(action!=='create') emit('changed')
    }
    branches.value=await api(path)
  } catch(e){error.value=explain(e)} finally {busy.value=false;emit('busy',false)}
}
onMounted(()=>run('list'))
</script>
<template>
<fieldset :disabled="busy">
  <div v-if="branches.length>1" class="row wrap">
    <select v-model="branch" aria-label="选择分支"><option v-for="b in branches" :key="b">{{ b }}</option></select>
    <button :disabled="branch===current" @click="run('checkout')">切换分支</button>
    <small>切换仅改变保存位置，保留当前人物内容。</small>
  </div>
  <template v-if="head">
    <h3>比较版本</h3>
    <label>起点<select v-model="from"><option v-for="c in detail.commits" :key="c.commit_id" :value="c.commit_id">{{ c.commit_id.slice(7,15) }} · {{ c.message }}</option></select></label>
    <label>目标<select v-model="to"><option v-for="c in detail.commits" :key="c.commit_id" :value="c.commit_id">{{ c.commit_id.slice(7,15) }} · {{ c.message }}</option></select></label>
    <button :disabled="from===to" @click="run('diff')">查看从起点到目标的变化</button>
    <section v-if="changes">
      <p v-if="!changes.length">两个版本的记录内容一致。</p>
      <div v-for="[key,kind] in changes" :key="key" class="row wrap"><strong>{{ labels[kind] || kind }}</strong>{{ types[key.split('/')[0]] }} <small>{{ key }}</small></div>
      <template v-if="changes.length && from===head">
        <p>恢复会在当前分支新增版本，保留原有历史。建议先备份工作区。</p>
        <small v-if="dirty">请先处理尚未发布的人格编辑。</small>
        <button :disabled="dirty" @click="run('restore')">恢复到目标版本</button>
      </template>
    </section>
    <form class="row wrap" @submit.prevent="run('create')">
      <input aria-label="分支名" v-model.trim="name" placeholder="分支名，例如 trial-1" required maxlength="64" pattern="[a-zA-Z0-9_\\-]+">
      <button :disabled="!name">从目标版本创建分支</button>
    </form>
  </template>
  <p v-if="error" role="alert">{{ error }}</p><p v-if="message" role="status">{{ message }}</p>
</fieldset>
</template>
<style scoped>
fieldset{border:0;padding:0;margin:20px 0;min-width:0}
h3,form,section{margin:18px 0}
label{display:block;margin:12px 0}
select{max-width:100%}
small{overflow-wrap:anywhere}
</style>
