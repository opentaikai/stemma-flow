<script lang="ts">
  import { onMount } from 'svelte';
  import type { GraphSceneDto } from '../types';

  let {
    scene = null,
    selectedId = null,
    onselect,
    onedit,
  }: {
    scene?: GraphSceneDto | null;
    selectedId?: string | null;
    onselect?: (personId: string | null) => void;
    onedit?: (personId: string) => void;
  } = $props();

  let container = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let width = $state(0);
  let height = $state(0);
  let ready = $state(false);
  let fittedScene = $state.raw<GraphSceneDto | null>(null);
  let panX = $state(0);
  let panY = $state(0);
  let zoom = $state(1);
  let dragging = false;
  let moved = false;
  let dragStartX = 0;
  let dragStartY = 0;
  let panStartX = 0;
  let panStartY = 0;

  function fitView(): void {
    if (!scene || width <= 0 || height <= 0) return;
    const bounds = scene.bounds;
    const bw = Math.max(1, bounds.max_x - bounds.min_x);
    const bh = Math.max(1, bounds.max_y - bounds.min_y);
    const scale = Math.min(width / bw, height / bh) * 0.92;
    zoom = Math.min(3, Math.max(0.02, scale));
    const cx = (bounds.min_x + bounds.max_x) / 2;
    const cy = (bounds.min_y + bounds.max_y) / 2;
    panX = -cx * zoom;
    panY = -cy * zoom;
  }

  function toWorld(screenX: number, screenY: number): [number, number] {
    return [(screenX - width / 2 - panX) / zoom, (screenY - height / 2 - panY) / zoom];
  }

  function hitNode(screenX: number, screenY: number): string | null {
    if (!scene) return null;
    const [wx, wy] = toWorld(screenX, screenY);
    for (let i = scene.nodes.length - 1; i >= 0; i--) {
      const node = scene.nodes[i];
      if (wx >= node.x && wx <= node.x + node.width && wy >= node.y && wy <= node.y + node.height) {
        return node.person_id;
      }
    }
    return null;
  }

  function resize(): void {
    if (!canvas || !container) return;
    const rect = container.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    width = Math.max(1, rect.width);
    height = Math.max(1, rect.height);
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    draw();
  }

  function draw(): void {
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const styles = getComputedStyle(document.documentElement);
    const background = styles.getPropertyValue('--graph-bg').trim() || '#f6f7f9';
    const lineColor = styles.getPropertyValue('--graph-line').trim() || '#8b93a1';
    const nodeFill = styles.getPropertyValue('--graph-node').trim() || '#ffffff';
    const nodeStroke = styles.getPropertyValue('--graph-node-stroke').trim() || '#c7ced8';
    const textColor = styles.getPropertyValue('--graph-text').trim() || '#1f2937';
    const selectedColor = styles.getPropertyValue('--accent').trim() || '#3b82f6';
    ctx.fillStyle = background;
    ctx.fillRect(0, 0, width, height);
    if (!scene) {
      return;
    }
    const sx = (x: number) => width / 2 + panX + x * zoom;
    const sy = (y: number) => height / 2 + panY + y * zoom;

    ctx.strokeStyle = lineColor;
    ctx.lineWidth = Math.max(1, Math.min(3, 1.5 * zoom));
    ctx.beginPath();
    for (const segment of scene.connectors) {
      ctx.moveTo(sx(segment.from[0]), sy(segment.from[1]));
      ctx.lineTo(sx(segment.to[0]), sy(segment.to[1]));
    }
    ctx.stroke();

    for (const node of scene.nodes) {
      const x = sx(node.x);
      const y = sy(node.y);
      const w = node.width * zoom;
      const h = node.height * zoom;
      if (x + w < 0 || y + h < 0 || x > width || y > height) continue;
      const selected = node.person_id === selectedId;
      ctx.fillStyle = nodeFill;
      ctx.strokeStyle = selected ? selectedColor : nodeStroke;
      ctx.lineWidth = selected ? 2.5 : 1;
      ctx.beginPath();
      if (typeof ctx.roundRect === 'function') {
        ctx.roundRect(x, y, w, h, Math.min(8, Math.max(2, 6 * zoom)));
      } else {
        ctx.rect(x, y, w, h);
      }
      ctx.fill();
      ctx.stroke();

      if (w > 34 && h > 16) {
        ctx.fillStyle = textColor;
        const fontSize = Math.max(9, Math.min(16, 13 * zoom));
        ctx.font = `${fontSize}px system-ui, sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        const label = node.display_name;
        const maxWidth = w - 10;
        let text = label;
        while (text.length > 3 && ctx.measureText(text).width > maxWidth) {
          text = `${text.slice(0, -2)}…`;
        }
        ctx.fillText(text, x + w / 2, y + h / 2);
      }
    }
  }

  function onPointerDown(event: PointerEvent): void {
    if (event.button !== 0 || !canvas) return;
    dragging = true;
    moved = false;
    dragStartX = event.clientX;
    dragStartY = event.clientY;
    panStartX = panX;
    panStartY = panY;
    canvas.setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: PointerEvent): void {
    if (!dragging) return;
    const dx = event.clientX - dragStartX;
    const dy = event.clientY - dragStartY;
    if (Math.abs(dx) + Math.abs(dy) > 4) moved = true;
    panX = panStartX + dx;
    panY = panStartY + dy;
  }

  function onPointerUp(event: PointerEvent): void {
    if (!dragging || !canvas) return;
    dragging = false;
    canvas.releasePointerCapture(event.pointerId);
    if (!moved) {
      const rect = canvas.getBoundingClientRect();
      const hit = hitNode(event.clientX - rect.left, event.clientY - rect.top);
      onselect?.(hit);
    }
  }

  function onDoubleClick(event: MouseEvent): void {
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const hit = hitNode(event.clientX - rect.left, event.clientY - rect.top);
    if (hit) onedit?.(hit);
  }

  function onWheel(event: WheelEvent): void {
    event.preventDefault();
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = event.clientX - rect.left;
    const my = event.clientY - rect.top;
    const [wx, wy] = toWorld(mx, my);
    const factor = Math.exp(-event.deltaY * 0.0015);
    zoom = Math.min(3, Math.max(0.02, zoom * factor));
    panX = mx - width / 2 - wx * zoom;
    panY = my - height / 2 - wy * zoom;
  }

  function zoomBy(factor: number): void {
    zoom = Math.min(3, Math.max(0.02, zoom * factor));
  }

  onMount(() => {
    if (!container) return;
    const observer = new ResizeObserver(() => resize());
    observer.observe(container);
    resize();
    ready = true;
    return () => observer.disconnect();
  });

  $effect(() => {
    if (ready && scene && scene !== fittedScene) {
      fittedScene = scene;
      fitView();
    }
  });

  $effect(() => {
    if (!ready) return;
    // Read the reactive values so the canvas repaints on scene or viewport changes.
    void scene;
    void selectedId;
    void panX;
    void panY;
    void zoom;
    void width;
    void height;
    draw();
  });
</script>

<div class="graph-wrap" bind:this={container}>
  {#if scene && scene.truncated}
    <div class="graph-notice">Large tree mode: showing the selected person’s immediate family.</div>
  {/if}
  <canvas
    bind:this={canvas}
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    ondblclick={onDoubleClick}
    onwheel={onWheel}
  ></canvas>
  <div class="graph-controls">
    <button onclick={() => zoomBy(1.2)}>+</button>
    <button onclick={() => zoomBy(1 / 1.2)}>−</button>
    <button onclick={() => fitView()}>Fit</button>
  </div>
</div>

<style>
  .graph-wrap {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--graph-bg);
  }
  canvas {
    display: block;
    cursor: grab;
  }
  canvas:active {
    cursor: grabbing;
  }
  .graph-controls {
    position: absolute;
    right: 12px;
    bottom: 12px;
    display: flex;
    gap: 4px;
  }
  .graph-controls button {
    min-width: 32px;
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--panel);
    color: var(--text);
    cursor: pointer;
  }
  .graph-notice {
    position: absolute;
    top: 10px;
    left: 50%;
    transform: translateX(-50%);
    padding: 4px 10px;
    border-radius: 6px;
    background: var(--panel);
    border: 1px solid var(--border);
    font-size: 0.85rem;
    color: var(--muted);
    z-index: 2;
  }
</style>
