import { defineComponent, onBeforeUnmount, onMounted } from 'vue'
import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { usePageHeader } from '@/composables/pageHeader.ts'

const TestView = defineComponent({
  setup() {
    const { setPageTitle, setPageDescription, resetPageHeader } = usePageHeader()
    onMounted(() => {
      setPageTitle('Updated title')
      setPageDescription('Updated description')
    })
    onBeforeUnmount(resetPageHeader)
  },
  template: '<div />',
})

describe('usePageHeader', () => {
  it('has no overrides by default', () => {
    expect(usePageHeader().titleOverride.value).toBeNull()
    expect(usePageHeader().descriptionOverride.value).toBeNull()
  })

  it('lets a view set the title and description on mount', () => {
    const wrapper = mount(TestView)

    expect(usePageHeader().titleOverride.value).toBe('Updated title')
    expect(usePageHeader().descriptionOverride.value).toBe('Updated description')

    wrapper.unmount()
  })

  it('resets the title and description when the view unmounts', () => {
    const wrapper = mount(TestView)
    wrapper.unmount()

    expect(usePageHeader().titleOverride.value).toBeNull()
    expect(usePageHeader().descriptionOverride.value).toBeNull()
  })
})
