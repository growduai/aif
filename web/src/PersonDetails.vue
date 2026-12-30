<script setup lang="ts">
import { computed } from 'vue'
const gender = defineModel<string>('gender', { required: true })
const month = defineModel<string>('month', { required: true })
const age = defineModel<string>('age', { required: true })
const today = new Date().toISOString().slice(0, 7)
const calculated = computed(() => {
  const [year, m] = month.value.split('-').map(Number)
  return Number(today.slice(0,4)) - year - Number(m > Number(today.slice(5)))
})
</script>
<template>
  <div class="details-grid">
    <label>性别<input v-model.trim="gender" maxlength="32" placeholder="选填"></label>
    <label>出生年月<input type="month" v-model="month" :max="today" min="0001-01" placeholder="YYYY-MM" @input="age=''"></label>
    <label>年龄（岁）
      <input v-if="month" :value="calculated" readonly>
      <input v-else type="number" min="0" max="150" step="1" placeholder="选填" :value="age" @input="age=($event.target as HTMLInputElement).value">
    </label>
  </div>
  <small>填出生年月后按月计算年龄。留空时可以设置固定年龄。</small>
</template>
<style scoped>
.details-grid{display:grid;grid-template-columns:1fr 1.6fr 1fr;gap:12px}
.details-grid label,.details-grid input{min-width:0;width:100%}
@media(max-width:560px){.details-grid{grid-template-columns:1fr}}
</style>
