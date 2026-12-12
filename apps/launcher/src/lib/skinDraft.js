// What the Skins view previews and what saving it changes. One rule: what the player sees in the preview is
// exactly what the chosen accounts end up wearing.
//
// An account is `{ skin: { id, image } | null, model, … }` as the backend sends it, or null when it is not
// available. Takumi has `cape` ({ id, image } | null); Minecraft has `capes` ([{ id, name, active, image }]).
//
// A draft holds only what the player touched (a missing key means "as it is"):
//   skin: { id, image, name? } | null · model: 'classic' | 'slim' · cape: { id, image } | null (Takumi)
//   officialCape: id | null (Minecraft)

export const usesTakumi = (target) => target !== 'minecraft';
export const usesMinecraft = (target) => target !== 'takumi';

const touched = (draft, key) => draft[key] !== undefined;

/** Drop the changes that do not apply to the chosen accounts, so nothing hidden is ever saved. */
export function retarget(draft, target) {
  const next = { ...draft };
  if (!usesTakumi(target)) delete next.cape;
  if (!usesMinecraft(target)) delete next.officialCape;
  return next;
}

/** `{ skin, model, cape, officialCape }` the preview shows; `cape` and `officialCape` as in a draft. */
export function wanted(target, takumi, minecraft, draft) {
  // For both accounts the starting point is the Takumi skin, or the Minecraft one if there is none.
  const base =
    target === 'minecraft' || (target === 'both' && !takumi?.skin && minecraft?.skin) ? minecraft : takumi;
  return {
    skin: touched(draft, 'skin') ? draft.skin : (base?.skin ?? null),
    model: draft.model ?? base?.model ?? 'classic',
    cape: touched(draft, 'cape') ? draft.cape : (takumi?.cape ?? null),
    officialCape: touched(draft, 'officialCape')
      ? draft.officialCape
      : (minecraft?.capes.find((cape) => cape.active)?.id ?? null),
  };
}

/** Image of the cape in the 3D preview: the Takumi one covers the official one, as in the game. */
export function previewCape(target, minecraft, look) {
  if (usesTakumi(target) && look.cape) return look.cape.image;
  if (!usesMinecraft(target)) return null;
  return minecraft?.capes.find((cape) => cape.id === look.officialCape)?.image ?? null;
}

function skinEdit(account, look) {
  if (!look.skin) return account.skin ? { action: 'remove' } : null;
  if (account.skin?.id === look.skin.id && account.model === look.model) return null;
  return { action: 'set', image: look.skin.image, model: look.model, name: look.skin.name ?? null };
}

/**
 * What to send to each account: `{ takumi, minecraft }`, each `{ skin, cape }` (null = leave it alone) or null
 * when that account does not change.
 */
export function edits(target, takumi, minecraft, draft) {
  const look = wanted(target, takumi, minecraft, draft);
  const result = { takumi: null, minecraft: null };

  if (usesTakumi(target) && takumi) {
    const skin = skinEdit(takumi, look);
    let cape = null;
    if ((takumi.cape?.id ?? null) !== (look.cape?.id ?? null))
      cape = look.cape ? { action: 'set', image: look.cape.image } : { action: 'remove' };
    if (skin || cape) result.takumi = { skin, cape };
  }

  if (usesMinecraft(target) && minecraft) {
    const skin = skinEdit(minecraft, look);
    const worn = minecraft.capes.find((cape) => cape.active)?.id ?? null;
    let cape = null;
    if (worn !== look.officialCape) cape = look.officialCape ? { action: 'set', id: look.officialCape } : { action: 'remove' };
    if (skin || cape) result.minecraft = { skin, cape };
  }
  return result;
}
