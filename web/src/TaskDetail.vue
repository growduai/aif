<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { X } from 'lucide-vue-next'
import { explain, request, stateLabel, type Artifact, type TaskDetail } from './api'

const props = defineProps<{ person: string; task: string }>()
const emit = defineEmits<{ busy: [value: boolean]; close: []; changed: [] }>()
const data = ref<TaskDetail>(), busy = ref(false), error = ref(''), notice = ref('')
const note = ref(''), body = ref(''), mode = ref<'' | 'return' | 'revise'>('')
const report = ref('')
const state = computed(() => data.value?.task.state || '')
function can(a: string) { return !!data.value?.actions.includes(a) && !busy.value }
async function run(fn: () => Promise<void>, done?: string) {
  if (busy.value) return
  error.value = ''; busy.value = true; emit('busy', true)
  try { await fn(); if (done) notice.value = done; emit('changed') } catch(e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
async function apply(path: string, payload: object, done: string) {
  await run(async () => { data.value = await (await request(`people/${props.person}/tasks/${props.task}/${path}`, payload)).json(); notice.value = done; mode.value = '' })
}
async function openArtifact(a: Artifact, download: boolean) {
  await run(async () => {
    const blob = await (await request(`people/${props.person}/tasks/${props.task}/artifacts/${a.step}/${a.index}`)).blob()
    if (a.kind === 'check_report' && !download) { report.value = await blob.text(); return }
    const url = URL.createObjectURL(blob)
    if (download) { const el = document.createElement('a'); el.href = url; el.download = a.path.split('/').pop() || a.kind; el.click(); setTimeout(() => URL.revokeObjectURL(url), 30000) }
    else window.open(url, '_blank')
  })
}
function accept() {
  const sha = data.value?.review?.sha256
  if (!confirm(sha ? '接受这版口播稿？接受后任务完成，录音与后续产物以这一版为准。' : '接受审核？接受后任务完成。')) return
  apply('accept', sha ? { sha256: sha } : {}, '已接受。')
}
function cancel() {
  if (confirm('取消任务？未完成的步骤不会再执行。')) apply('cancel', {}, '已取消。')
}
onMounted(() => run(async () => {
  data.value = await (await request(`people/${props.person}/tasks/${props.task}`)).json()
  body.value = data.value?.review?.body || ''
}))
function summary(v: unknown) { const s = JSON.stringify(v); return s && s !== 'null' ? (s.length > 120 ? s.slice(0, 120) + '…' : s) : '' }
</script>

<template>
  <section class="task" aria-label="任务详情">
    <div class="row"><h3>{{ data?.task.title || '任务详情' }}</h3><small v-if="data">{{ stateLabel(state) }} · {{ data.task.task_id.slice(-8) }}</small>
      <span class="spacer"></span><button class="plain" :disabled="busy" @click="emit('close')"><X/> 收起</button></div>
    <p v-if="!data && !error">正在读取…</p>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <template v-if="data">
      <p v-if="data.task.stop_reason && ['Paused', 'NeedsHuman', 'Failed'].includes(state)" class="stop">停止原因：{{ data.task.stop_reason }}</p>
      <p v-if="data.task.goal" class="goal">{{ data.task.goal }}</p>
      <h4>步骤</h4>
      <ol class="steps-list">
        <li v-for="s in data.task.steps" :key="s.step_id"><code>{{ s.ordinal }}</code><strong>{{ s.kind }}</strong><span :class="['badge', s.status]">{{ s.status }}</span>
          <small v-if="summary(s.verify_result)">校验 {{ summary(s.verify_result) }}</small><small v-else-if="summary(s.output_refs)">产物 {{ summary(s.output_refs) }}</small></li>
        <li v-if="!data.task.steps.length" class="none">还没有步骤记录。</li>
      </ol>
      <template v-if="data.artifacts.length">
        <h4>产物</h4>
        <ul class="artifacts">
          <li v-for="a in data.artifacts" :key="a.step + a.index"><code>{{ a.kind }}</code><span :title="a.sha256">{{ a.path }}</span>
            <button v-if="a.kind==='preview'" @click="openArtifact(a, false)">打开预览</button>
            <button v-else-if="a.kind==='check_report'" @click="openArtifact(a, false)">{{ report ? '重新查看' : '查看' }}</button>
            <button v-else class="plain" @click="openArtifact(a, true)">下载</button></li>
        </ul>
        <pre v-if="report" class="report">{{ report }}</pre>
      </template>
      <template v-if="data.review">
        <h4>口播稿 · 第 {{ data.review.revision }} 版 <span :class="['badge', data.review.status]">{{ data.review.status }}</span></h4>
        <p v-if="data.review.note" class="stop">退回理由：{{ data.review.note }}</p>
        <textarea v-if="mode==='revise'" v-model="body" rows="14" aria-label="修订口播稿"></textarea>
        <pre v-else>{{ data.review.body }}</pre>
        <p v-if="mode==='revise'" class="hint">保存后生成新一版待审稿，与当前稿相同的内容会被拒绝。</p>
      </template>
      <div v-if="mode==='return'"><textarea v-model="note" rows="3" aria-label="退回理由" placeholder="说明哪些段落需要修改"></textarea></div>
      <div class="row actions">
        <template v-if="mode==='return'"><button class="primary" :disabled="busy || !note.trim()" @click="apply('return', { note }, '已退回，修订后重新审核。')">确认退回</button><button :disabled="busy" @click="mode=''">取消</button></template>
        <template v-else-if="mode==='revise'"><button class="primary" :disabled="busy || !body.trim()" @click="apply('revise', { body }, '已保存为新版待审稿。')">保存修订</button><button :disabled="busy" @click="mode=''; body = data.review?.body || ''">取消</button></template>
        <template v-else>
          <button v-if="can('accept')" class="primary" @click="accept">{{ data.review ? '接受口播稿' : '接受审核' }}</button>
          <button v-if="can('return')" @click="mode='return'">退回修改</button>
          <button v-if="can('revise')" @click="mode='revise'">直接修订</button>
          <button v-if="can('pause')" @click="apply('pause', {}, '已暂停。')">暂停</button>
          <button v-if="can('cancel')" class="plain" @click="cancel">取消任务</button>
        </template>
      </div>
    </template>
  </section>
</template>

<style scoped>
.task { border-top: 1px solid var(--line); padding-top: 14px; margin-top: 18px }
.task h3 { margin: 0 }
.task h4 { margin: 18px 0 8px; display: flex; align-items: center; gap: 10px }
.stop, .goal { background: #fff; border-radius: 10px; padding: 10px 14px; font-size: 14px; margin: 12px 0 0 }
.goal { white-space: pre-wrap }
.steps-list { list-style: none; padding: 0; margin: 0; font-size: 14px }
.steps-list li { display: flex; gap: 12px; align-items: baseline; padding: 8px 0; border-bottom: 1px solid var(--line); flex-wrap: wrap }
.steps-list .none { border: 0; color: #456459 }
.steps-list code { background: #fff; padding: 1px 6px; border-radius: 5px }
.steps-list small { color: #456459; overflow-wrap: anywhere }
.badge { font-size: 12px; padding: 1px 9px; border-radius: 999px; background: #e9efe9; color: #1a433a }
.badge.pending, .badge.returned { background: #fff1d6; color: #7a5200 }
.badge.running, .badge.review { background: #e3ecf7; color: #1f3f66 }
.badge.failed { background: #fde2df; color: #8a2a22 }
pre, textarea { background: #fff; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 14px }
.actions { margin-top: 14px }
.hint { font-size: 13px; color: #456459; margin: 6px 0 0 }
.artifacts { list-style: none; padding: 0; margin: 0 0 14px; font-size: 14px }
.artifacts li { display: flex; gap: 10px; align-items: center; padding: 6px 0; border-bottom: 1px solid var(--line) }
.artifacts span { flex: 1; overflow-wrap: anywhere }
.report { max-height: 360px; overflow: auto; padding: 12px 16px; border-radius: 10px }
</style>
