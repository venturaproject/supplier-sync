import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import type { Account } from "../../domain/models";
import { authApi } from "../../services/auth-api";
import { t } from "../../i18n";

export function LoginPage({ onLogin }: { onLogin: (account: Account) => void }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const login = useMutation({ mutationFn: () => authApi.signIn(email, password), onSuccess: onLogin });
  return (
    <main className="auth-shell">
      <section className="auth-brand-panel">
        <a className="auth-brand-lockup" href="#"><span className="brand-icon">S</span><span>SUPPLIER<span className="brand-dot">.</span><small>CATALOG OPERATIONS</small></span></a>
        <div className="auth-brand-center">
          <div className="auth-symbol"><span className="supplier-symbol">S</span></div>
          <span>{t("login.tagline")}</span><p>{t("login.description")}</p>
          <div className="auth-points"><span><b>✓</b> {t("login.catalogStock")}</span><span><b>✓</b> {t("login.adminAccess")}</span></div>
        </div>
        <small className="auth-copyright">SUPPLIER SYNC © {new Date().getFullYear()}</small>
        <div className="auth-orbit orbit-one" /><div className="auth-orbit orbit-two" />
      </section>
      <section className="auth-form-side">
        <form className="auth-card" onSubmit={(event) => { event.preventDefault(); login.mutate(); }}>
          <div className="auth-language"><span className="eyebrow">SUPPLIER OPERATIONS</span></div>
          <div className="auth-title"><span className="auth-mobile-mark">S</span><h1>{t("login.welcome")}</h1><p>{t("login.descriptionShort")}</p></div>
          <label>{t("login.email")}<input type="email" autoComplete="username" placeholder={t("login.emailPlaceholder")} required value={email} onChange={(event) => setEmail(event.target.value)} /></label>
          <label>{t("login.password")}<span className="password-input-wrap"><input type={showPassword ? "text" : "password"} autoComplete="current-password" placeholder="••••••••••••" required value={password} onChange={(event) => setPassword(event.target.value)} /><button className="password-visibility-toggle" type="button" aria-label={showPassword ? t("login.hidePassword") : t("login.showPassword")} aria-pressed={showPassword} onClick={() => setShowPassword((visible) => !visible)}>{showPassword ? <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3l18 18M10.6 10.6a2 2 0 002.8 2.8" /><path d="M9.9 5.2A10.8 10.8 0 0112 5c5.5 0 9 7 9 7a15.7 15.7 0 01-3 3.8M6.2 6.2C3.9 7.7 2 12 2 12s3.5 7 10 7a10.5 10.5 0 004.1-.8" /></svg> : <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" /><circle cx="12" cy="12" r="3" /></svg>}</button></span></label>
          {login.isError && <div className="inline-error" role="alert">{t("login.invalid")}</div>}
          <button className="login-submit" type="submit" disabled={login.isPending}>{login.isPending ? <><span className="spinner" /> {t("login.signingIn")}</> : <>▣ &nbsp; {t("login.signIn")}</>}</button>
          <span className="auth-secure-note">◈ &nbsp; {t("login.secure")}</span><div className="auth-divider"><span /></div>
          <p className="auth-help">{t("login.needAccess")}</p>
        </form>
      </section>
    </main>
  );
}
