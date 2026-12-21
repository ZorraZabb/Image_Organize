<script>
  import PhotoGrid from "../components/PhotoGrid.svelte";
  let { title, filter, hint = "" } = $props();
</script>

<div class="page">
  <h1>{title}</h1>
  {#if hint}<p class="muted">{hint}</p>{/if}
  <PhotoGrid {filter} />
</div>
