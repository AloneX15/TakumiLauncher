import { describe, expect, it } from 'vitest';
import { edits, previewCape, retarget, wanted } from './skinDraft.js';

const image = (id) => ({ id, image: `data:${id}` });
const takumi = (extra = {}) => ({ skin: image('a'), model: 'classic', cape: null, ...extra });
const minecraft = (extra = {}) => ({
  skin: image('b'),
  model: 'slim',
  capes: [
    { id: 'c1', name: 'Migrator', active: false, image: 'data:c1' },
    { id: 'c2', name: 'Vanilla', active: true, image: 'data:c2' },
  ],
  ...extra,
});

describe('what is saved', () => {
  it('is nothing until something changes', () => {
    expect(edits('takumi', takumi(), minecraft(), {})).toEqual({ takumi: null, minecraft: null });
    expect(edits('minecraft', takumi(), minecraft(), {})).toEqual({ takumi: null, minecraft: null });
  });

  it('only touches the chosen account', () => {
    const draft = { skin: { ...image('n'), name: 'Nueva' }, model: 'slim' };
    const skin = { action: 'set', image: 'data:n', model: 'slim', name: 'Nueva' };
    expect(edits('takumi', takumi(), minecraft(), draft)).toEqual({ takumi: { skin, cape: null }, minecraft: null });
    expect(edits('minecraft', takumi(), minecraft(), draft)).toEqual({ takumi: null, minecraft: { skin, cape: null } });
    expect(edits('both', takumi(), minecraft(), draft)).toEqual({
      takumi: { skin, cape: null },
      minecraft: { skin, cape: null },
    });
  });

  it('gives both accounts the skin of the preview', () => {
    // Different skins: the preview starts from Takumi's, so only Minecraft changes.
    const result = edits('both', takumi(), minecraft(), {});
    expect(result.takumi).toBeNull();
    expect(result.minecraft.skin).toMatchObject({ image: 'data:a', model: 'classic' });
    // Without a Takumi skin it starts from Minecraft's.
    const fromMinecraft = edits('both', takumi({ skin: null }), minecraft(), {});
    expect(fromMinecraft.takumi.skin).toMatchObject({ image: 'data:b', model: 'slim' });
    expect(fromMinecraft.minecraft).toBeNull();
    // The same one in both: nothing to do.
    expect(edits('both', takumi({ skin: image('b'), model: 'slim' }), minecraft(), {})).toEqual({
      takumi: null,
      minecraft: null,
    });
  });

  it('changes only the arms', () => {
    expect(edits('takumi', takumi(), null, { model: 'slim' }).takumi.skin).toMatchObject({
      action: 'set',
      image: 'data:a',
      model: 'slim',
    });
    expect(edits('takumi', takumi(), null, { model: 'classic' }).takumi).toBeNull();
  });

  it('removes a skin only where there is one', () => {
    const result = edits('both', takumi({ skin: null }), minecraft(), { skin: null });
    expect(result).toEqual({ takumi: null, minecraft: { skin: { action: 'remove' }, cape: null } });
  });

  it('never saves to an account that could not be read', () => {
    expect(edits('both', takumi(), null, { skin: image('n') }).minecraft).toBeNull();
    expect(edits('both', null, minecraft(), { skin: image('n') }).takumi).toBeNull();
  });

  it('handles each kind of cape in its own account', () => {
    expect(edits('both', takumi({ skin: image('b'), model: 'slim' }), minecraft(), { cape: image('k'), officialCape: null })).toEqual({
      takumi: { skin: null, cape: { action: 'set', image: 'data:k' } },
      minecraft: { skin: null, cape: { action: 'remove' } },
    });
    expect(edits('minecraft', takumi(), minecraft(), { officialCape: 'c1' }).minecraft.cape).toEqual({ action: 'set', id: 'c1' });
    expect(edits('minecraft', takumi(), minecraft(), { officialCape: 'c2' }).minecraft).toBeNull();
    expect(edits('takumi', takumi({ cape: image('k') }), null, { cape: null }).takumi.cape).toEqual({ action: 'remove' });
  });
});

describe('the preview', () => {
  it('forgets changes that do not apply to the new account', () => {
    const draft = { skin: image('n'), cape: image('k'), officialCape: 'c1' };
    expect(retarget(draft, 'minecraft')).toEqual({ skin: image('n'), officialCape: 'c1' });
    expect(retarget(draft, 'takumi')).toEqual({ skin: image('n'), cape: image('k') });
    expect(retarget(draft, 'both')).toEqual(draft);
  });

  it('shows the cape other players would see', () => {
    const look = (target, draft = {}, t = takumi()) => wanted(target, t, minecraft(), draft);
    expect(previewCape('minecraft', minecraft(), look('minecraft'))).toBe('data:c2');
    expect(previewCape('minecraft', minecraft(), look('minecraft', { officialCape: null }))).toBeNull();
    expect(previewCape('takumi', minecraft(), look('takumi'))).toBeNull();
    expect(previewCape('both', minecraft(), look('both'))).toBe('data:c2');
    expect(previewCape('both', minecraft(), look('both', {}, takumi({ cape: image('k') })))).toBe('data:k');
  });

  it('works while the accounts are still loading', () => {
    expect(wanted('takumi', null, null, {})).toEqual({ skin: null, model: 'classic', cape: null, officialCape: null });
    expect(edits('both', null, null, { skin: image('n') })).toEqual({ takumi: null, minecraft: null });
  });
});
