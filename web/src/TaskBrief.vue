<script setup lang="ts">
import {computed} from 'vue'
import {proposal,structured,readable} from './readable'
import Fields from './Fields.vue'
const props=defineProps<{goal:string;planned:boolean}>()
const plan=computed(()=>proposal(props.goal))
</script>
<template>
 <section v-if="plan" class="brief">
  <header>{{planned?'即将执行':'原始方案'}} · {{readable(plan.operation)}} <small>{{plan.provider}}</small></header>
  <p v-if="plan.permissions">声明权限 · {{plan.permissions}}</p>
  <p v-if="planned" class="guidance">请核对下方内容。确认后，扩展会以本机用户权限运行。</p>
  <Fields :value="plan.input"/>
  <details><summary>查看原始任务与参数</summary><pre>{{goal}}</pre></details>
 </section>
 <Fields v-else-if="structured(goal)" :value="structured(goal)"/>
 <p v-else class="plain-goal">{{goal}}</p>
</template>
<style scoped>
.brief,.plain-goal{margin:1rem 0;line-height:1.75;overflow-wrap:anywhere}
.brief{display:grid;gap:16px;padding:clamp(14px,3vw,24px);border-radius:16px;background:#f2f7f4;border:1px solid #dae7df}
header{font-weight:650;color:#194c3e;font-size:1.1rem}
small{display:inline-block;margin-left:6px;font-weight:500}
.guidance{color:#744806}
pre,.plain-goal{white-space:pre-wrap}
summary{cursor:pointer;color:#365e54}
</style>
