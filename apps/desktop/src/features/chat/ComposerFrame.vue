<template>
  <section class="compose">
    <div class="compose-draft"><slot /></div>
    <div class="compose-tools">
      <div class="compose-options"><slot name="tools" /></div>
      <slot name="send" />
    </div>
  </section>
</template>

<style scoped>
.compose {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr) var(--composer-tools-width);
  grid-template-rows: var(--composer-height);
  background: var(--color-field);
  border-top: 1px solid var(--color-divider);
}
.compose-draft {
  position: relative;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: var(--space-1);
}
.compose-draft :deep(.draft-field) {
  flex: 1;
  min-height: 0;
  line-height: var(--composer-line-height);
}
.compose-draft :deep(.suggestions) {
  position: absolute;
  z-index: 1;
  bottom: 100%;
  inset-inline: 0 auto;
  max-width: 100%;
}
.compose-tools {
  display: grid;
  grid-template-rows: 1fr 1fr;
  border-left: 1px solid var(--color-divider);
}
.compose-options {
  display: flex;
  align-items: stretch;
  justify-content: center;
  background: var(--color-control);
}
.compose-tools :deep(.icon-button) {
  width: 100%;
  height: 100%;
  border-radius: 0;
  font-size: var(--text-heading);
}
.compose-options :deep(.count) {
  align-self: center;
  color: var(--color-text-muted);
  font-size: var(--text-caption);
  line-height: 1;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
</style>
