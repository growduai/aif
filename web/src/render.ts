// 模型回复按 Markdown 渲染，输出经 DOMPurify 清理：不允许脚本、样式、表单、内嵌框架，
// 链接统一新窗口打开并断开 opener 引用。页面 CSP 另行禁止远端资源，图片只能来自同源。
import DOMPurify from 'dompurify'
import { marked } from 'marked'

marked.setOptions({ breaks: true, gfm: true })
DOMPurify.addHook('afterSanitizeAttributes', node => {
  if (node.tagName === 'A') {
    node.setAttribute('target', '_blank')
    node.setAttribute('rel', 'noopener noreferrer nofollow')
  }
  // 只放行相对地址与 data: 图片，外链图片换成文字说明，避免向第三方泄露本机访问。
  if (node.tagName === 'IMG') {
    const src = node.getAttribute('src') || ''
    if (!/^(\.?\.?\/|data:image\/)/.test(src)) {
      const note = document.createElement('span')
      note.className = 'external-image'
      note.textContent = '[外部图片已移除]'
      node.replaceWith(note)
    } else node.setAttribute('loading', 'lazy')
  }
  // 链接只放行 http(s) 与相对地址。
  if (node.tagName === 'A') {
    const href = node.getAttribute('href') || ''
    if (href && !/^(https?:\/\/|\.?\.?\/|#)/.test(href)) node.removeAttribute('href')
  }
})

export function render(source: string): string {
  if (!source) return ''
  return DOMPurify.sanitize(marked.parse(source, { async: false }), {
    FORBID_TAGS: ['style', 'form', 'input', 'button', 'iframe', 'object', 'embed', 'svg', 'math'],
    FORBID_ATTR: ['style', 'srcset'],
  })
}
