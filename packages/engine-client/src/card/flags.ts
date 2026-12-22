// The numbers of WebGPU's flags (they are part of the standard; the type library has no names for them).
export const BufferUse = {
  MAP_READ: 0x1,
  COPY_SRC: 0x4,
  COPY_DST: 0x8,
  UNIFORM: 0x40,
  STORAGE: 0x80,
  INDIRECT: 0x100,
  QUERY_RESOLVE: 0x200,
} as const;
export const TextureUse = { COPY_SRC: 0x1, COPY_DST: 0x2, TEXTURE: 0x4, STORAGE: 0x8, RENDER: 0x10 } as const;
export const MAP_READ = 0x1;
export const COMPUTE_STAGE = 0x4;
