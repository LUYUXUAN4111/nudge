//! 后端少量文案的多语言表（托盘菜单、预设提醒、庆祝窗口标题、预览文案）。
//! 界面文案在前端 src/locales。表里没有的语言/键会回退到 lib.rs 里的中英双语。

/// 语言顺序：zh-TW, ja, ko, fr, de, ru, es, pt（简体中文和英文在 lib.rs 的 tr() 里）
const LANGS: [&str; 8] = ["zh-TW", "ja", "ko", "fr", "de", "ru", "es", "pt"];

const TABLE: &[(&str, [&str; 8])] = &[
    ("app", ["提個醒", "Nudge", "Nudge", "Nudge", "Nudge", "Nudge", "Nudge", "Nudge"]),
    ("open", ["開啟設定", "設定を開く", "설정 열기", "Ouvrir les réglages", "Einstellungen öffnen", "Открыть настройки", "Abrir ajustes", "Abrir definições"]),
    ("toggle", ["暫停 / 恢復監測", "監視の一時停止 / 再開", "모니터링 일시중지 / 재개", "Pause / reprise de la surveillance", "Überwachung pausieren / fortsetzen", "Пауза / возобновление мониторинга", "Pausar / reanudar supervisión", "Pausar / retomar monitorização"]),
    ("test", ["測試提醒", "リマインドをテスト", "알림 테스트", "Tester un rappel", "Erinnerung testen", "Проверить напоминание", "Probar aviso", "Testar lembrete"]),
    ("party", ["預覽慶祝動畫", "お祝いアニメをプレビュー", "축하 애니메이션 미리보기", "Aperçu de la célébration", "Feier-Animation ansehen", "Просмотр анимации поздравления", "Vista previa de la celebración", "Pré-visualizar a celebração"]),
    ("quit", ["結束", "終了", "종료", "Quitter", "Beenden", "Выход", "Salir", "Sair"]),
    ("goal", ["目標達成", "目標達成", "목표 달성", "Objectif atteint", "Ziel erreicht", "Цель достигнута", "Objetivo cumplido", "Meta cumprida"]),
    ("prevTitle", ["提醒預覽", "リマインドのプレビュー", "알림 미리보기", "Aperçu du rappel", "Vorschau der Erinnerung", "Просмотр напоминания", "Vista previa del aviso", "Pré-visualização do lembrete"]),
    ("prevBody", ["提醒會像這樣出現在你選的位置", "リマインドはこのように選んだ位置に表示されます", "알림이 선택한 위치에 이렇게 표시됩니다", "Les rappels apparaîtront ainsi à l'endroit choisi", "So erscheinen Erinnerungen an der gewählten Stelle", "Напоминания будут появляться вот так, в выбранном месте", "Los avisos aparecerán así en la posición elegida", "Os lembretes vão aparecer assim na posição escolhida"]),
    ("updTitle", ["發現新版本", "新しいバージョン", "새 버전", "Nouvelle version", "Neue Version", "Новая версия", "Nueva versión", "Nova versão"]),
    ("updBody", ["下載安裝後程式會自動重新啟動", "インストール後にアプリが再起動します", "설치 후 앱이 다시 시작됩니다", "L'application redémarre après l'installation", "Nach der Installation startet die App neu", "После установки приложение перезапустится", "La aplicación se reinicia tras instalar", "A aplicação reinicia após a instalação"]),
    ("updAction", ["立即更新", "今すぐ更新", "지금 업데이트", "Mettre à jour", "Jetzt aktualisieren", "Обновить", "Actualizar ahora", "Atualizar agora"]),
    ("waterTitle", ["喝水", "水を飲む", "물 마시기", "Boire de l'eau", "Wasser trinken", "Выпить воды", "Beber agua", "Beber água"]),
    ("waterBody", ["起來活動一下，順便喝杯水吧", "立ち上がって体を動かし、水を一杯飲みましょう", "일어나서 몸을 풀고 물 한 잔 마셔요", "Levez-vous, bougez un peu et buvez un verre d'eau", "Steh auf, beweg dich und trink ein Glas Wasser", "Встаньте, разомнитесь и выпейте стакан воды", "Levántate, muévete un poco y bebe un vaso de agua", "Levante-se, mexa-se um pouco e beba um copo de água"]),
    ("waterAction", ["我喝了 ✓", "飲んだ ✓", "마셨어요 ✓", "J'ai bu ✓", "Getrunken ✓", "Выпил ✓", "Ya bebí ✓", "Já bebi ✓"]),
];

/// 查表：语言不在表里（简体中文/英文）或键不存在时返回 None
pub fn lookup(l: &str, key: &str) -> Option<&'static str> {
    let idx = LANGS.iter().position(|x| *x == l)?;
    TABLE.iter().find(|(k, _)| *k == key).map(|(_, v)| v[idx])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_works() {
        assert_eq!(lookup("ja", "quit"), Some("終了"));
        assert_eq!(lookup("zh", "quit"), None);
        assert_eq!(lookup("fr", "nope"), None);
    }
}
