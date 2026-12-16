// Profile in the bottom-left corner and the "Manage Profiles" menu.
import { useState } from "react";
import { api, errorCode, errorMessage, type ProfileMeta } from "../api";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Avatar, Confirm, Field, Modal, usePopover } from "./ui";

export function ProfileMenu({ onSwitch, onAdd }: { onSwitch: (id: string) => void; onAdd: () => void }) {
  const t = useT();
  const { me, profiles, settings, lock } = useApp();
  const { open, setOpen, ref } = usePopover();
  const [manage, setManage] = useState(false);
  // A new profile is created from the sign-in screen, so the current one gets locked; say so before, not after.
  const [adding, setAdding] = useState(false);
  if (!me) return null;
  return (
    <div ref={ref} style={{ position: "relative", marginTop: "auto" }}>
      {open && (
        <div className="popover raised" style={{ bottom: "calc(100% + 8px)", insetInlineStart: 0 }} role="menu">
          {profiles.profiles
            .filter((p) => p.id !== me.id)
            .map((p) => (
              <button
                key={p.id}
                className="menu-item"
                role="menuitem"
                onClick={() => {
                  setOpen(false);
                  onSwitch(p.id);
                }}
              >
                <span className="row">
                  <Avatar name={p.name} color={p.color} />
                  {p.name}
                </span>
              </button>
            ))}
          {profiles.profiles.length > 1 && <div className="menu-sep" />}
          <button
            className="menu-item"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              setAdding(true);
            }}
          >
            <span className="row">
              <Icon name="plus" />
              {t("prof.add")}
            </span>
          </button>
          <button
            className="menu-item"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              setManage(true);
            }}
          >
            <span className="row">
              <Icon name="users" />
              {t("prof.manage")}
            </span>
          </button>
          <button
            className="menu-item"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              lock();
            }}
          >
            <span className="row">
              <Icon name="lock" />
              {t("prof.lock")}
            </span>
          </button>
        </div>
      )}
      <button
        className="profile-chip"
        onClick={() => setOpen(!open)}
        aria-haspopup="menu"
        aria-expanded={open}
        title={t("prof.manage")}
      >
        <Avatar name={me.name} color={me.color} avatarId={settings.avatarId as string | undefined} />
        <span className="who grow">
          <b>{me.name}</b>
          <br />
          <small className="muted">{me.login}</small>
        </span>
      </button>
      {manage && (
        <ManageProfiles
          onClose={() => setManage(false)}
          onAdd={() => {
            setManage(false);
            setAdding(true);
          }}
        />
      )}
      {adding && (
        <Confirm
          text={t("prof.addConfirm", { name: me.name })}
          yesLabel={t("prof.add")}
          onNo={() => setAdding(false)}
          onYes={() => {
            setAdding(false);
            onAdd();
          }}
        />
      )}
    </div>
  );
}

function ManageProfiles({ onClose, onAdd }: { onClose: () => void; onAdd: () => void }) {
  const t = useT();
  const { me, profiles, reloadProfiles, setMe, updateMe, fail, toast } = useApp();
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [deleting, setDeleting] = useState<ProfileMeta | null>(null);
  const [pw, setPw] = useState("");
  const [err, setErr] = useState<string | null>(null);

  const rename = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!renaming) return;
    try {
      const m = await api.renameProfile(renaming.id, renaming.name);
      if (m.id === me?.id) updateMe(m);
      await reloadProfiles();
      setRenaming(null);
    } catch (x) {
      fail(x);
    }
  };

  const remove = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!deleting) return;
    try {
      await api.deleteProfile(deleting.id, pw);
      toast(t("prof.deleted"));
      const wasMe = deleting.id === me?.id;
      setDeleting(null);
      setPw("");
      if (wasMe) setMe(null);
      else await reloadProfiles();
    } catch (x) {
      setErr(errorCode(x) === "wrong_secret" ? t("unlock.wrong") : errorMessage(x));
    }
  };

  return (
    <Modal
      title={t("prof.manage")}
      onClose={onClose}
      footer={
        <button className="btn" onClick={onAdd}>
          <Icon name="plus" size={16} />
          {t("prof.add")}
        </button>
      }
    >
      <div className="stack">
        {profiles.profiles.map((p) => (
          <div key={p.id} className="content-card row" style={{ padding: "10px 12px" }}>
            <Avatar name={p.name} color={p.color} />
            {renaming?.id === p.id ? (
              <form className="row grow" onSubmit={rename}>
                <input
                  className="input grow"
                  value={renaming.name}
                  onChange={(e) => setRenaming({ id: p.id, name: e.target.value })}
                  autoFocus
                  maxLength={60}
                />
                <button className="btn sm primary">{t("common.save")}</button>
              </form>
            ) : (
              <div className="grow">
                <b>{p.name}</b> {p.id === me?.id && <span className="badge">{t("prof.current")}</span>}
                <div className="muted small">
                  {t("onb.login")}: {p.login}
                </div>
              </div>
            )}
            <button
              className="icon-btn sm"
              aria-label={t("prof.rename")}
              title={t("prof.rename")}
              onClick={() => setRenaming({ id: p.id, name: p.name })}
            >
              <Icon name="edit" size={15} />
            </button>
            <button
              className="icon-btn sm"
              aria-label={t("prof.delete")}
              title={t("prof.delete")}
              onClick={() => {
                setDeleting(p);
                setErr(null);
                setPw("");
              }}
            >
              <Icon name="trash" size={15} />
            </button>
          </div>
        ))}
      </div>
      {deleting && (
        <Modal title={t("prof.delete")} onClose={() => setDeleting(null)}>
          <form className="stack" onSubmit={remove}>
            <p style={{ margin: 0 }}>{t("prof.deleteText", { name: deleting.name })}</p>
            <Field label={t("common.password")} error={err}>
              <input
                className="input"
                type="password"
                value={pw}
                onChange={(e) => setPw(e.target.value)}
                required
                autoFocus
              />
            </Field>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setDeleting(null)}>
                {t("common.cancel")}
              </button>
              <button className="btn danger">{t("common.delete")}</button>
            </div>
          </form>
        </Modal>
      )}
    </Modal>
  );
}
