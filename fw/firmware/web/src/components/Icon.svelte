<script>
  // One of the <symbol>s in index.html: <Icon name="eject" /> uses #i-eject.
  let { name, solid = false } = $props();
</script>

<svg class={solid ? 'ic solid' : 'ic'} aria-hidden="true"><use href="#i-{name}" /></svg>

<style>
  /* :where() leaves these at zero specificity, so the users' own .ic rules win. */
  :where(.ic) {
    width: 20px;
    height: 20px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :where(.ic.solid) {
    fill: currentColor;
    stroke: none;
  }
</style>
