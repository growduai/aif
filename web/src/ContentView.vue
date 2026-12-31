<script setup lang="ts">
import {computed} from 'vue'
import Fields from './Fields.vue'
import {structured} from './readable'
const props=defineProps<{text:string}>()
const data=computed(()=>structured(props.text))
</script>
<template>
 <template v-if="data">
  <Fields :value="data"/>
  <details><summary>查看原始数据</summary><pre>{{text}}</pre></details>
 </template>
 <slot v-else><pre>{{text}}</pre></slot>
</template>
