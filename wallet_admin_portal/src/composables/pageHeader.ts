import { ref } from 'vue'

const titleOverride = ref<string | null>(null)
const descriptionOverride = ref<string | null>(null)
const isPageHeaderHidden = ref(false)

/** Lets a view customize PageLayout's route-based header. */
export function usePageHeader() {
  function setPageTitle(title: string) {
    titleOverride.value = title
  }

  function setPageDescription(description: string | null) {
    descriptionOverride.value = description
  }

  function setPageHeaderHidden(hidden: boolean) {
    isPageHeaderHidden.value = hidden
  }

  /** Restores the route-based header. */
  function resetPageHeader() {
    titleOverride.value = null
    descriptionOverride.value = null
    isPageHeaderHidden.value = false
  }

  return {
    titleOverride,
    descriptionOverride,
    isPageHeaderHidden,
    setPageTitle,
    setPageDescription,
    setPageHeaderHidden,
    resetPageHeader,
  }
}
