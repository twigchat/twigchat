<template>
  <main class="home">
    <header>
      <img :src="okayeg" alt="" width="96" height="96" />
      <h1>hi</h1>
    </header>
  </main>
</template>

<script setup lang="ts">
import okayeg from '../../assets/okayeg.png'
</script>

<style scoped>
.home {
  display: grid;
  place-items: center;
  height: 100%;
  padding: var(--space-4);
}

header {
  display: grid;
  justify-items: center;
  gap: var(--space-2);
  text-align: center;
}

h1 {
  margin: 0;
  font-size: var(--text-heading);
  font-weight: 500;
  line-height: 2rem;
  letter-spacing: -0.02em;
}

img {
  object-fit: contain;
}
</style>
