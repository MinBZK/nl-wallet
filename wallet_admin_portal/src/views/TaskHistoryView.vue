<template>
  <LoadingState v-if="loading" />
  <PageErrorState v-else-if="error" @retry="load" />
  <TasksTable
    v-else
    variant="history"
    :tasks="tasks ?? []"
    empty-title="Geen taken gevonden"
    empty-description="Controleer je zoekcriteria. Pas je filters aan en probeer het opnieuw."
  />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { fetchTaskHistory } from '@/api/tasks.ts'
import { useAsyncData } from '@/composables/asyncData.ts'
import { useAuth } from '@/composables/authentication.ts'
import { Privilege } from '@/types/privilege.ts'
import TasksTable from '@/components/tasks/TasksTable.vue'
import LoadingState from '@/components/LoadingState.vue'
import PageErrorState from '@/components/ui/PageErrorState.vue'

const { loggedInUser } = useAuth()
const historyView = computed(() =>
  loggedInUser.value?.privileges.includes(Privilege.ShowAllTasks) ? 'all_completed' : 'history',
)

const {
  data: tasks,
  loading,
  error,
  load,
} = useAsyncData(() => fetchTaskHistory(historyView.value))
</script>
