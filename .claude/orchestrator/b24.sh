# browser tests of engine 24, two parts at once in one turn; first argument 1 or 2 (which half)
O=~/.cache/bidcad/work/orchestrator; J="/media/dikay/Disco F/BidCad/.claude/worktrees/join"
cp -p $O/tools/ab.config.ts "$J/e2e/" 2>/dev/null || ls "$J/e2e/ab.config.ts"
if [ "$1" = 1 ]; then
bash $O/tools/part.sh p1 47331 handles handles-kinds split-view interaction view3d-toolbar & bash $O/tools/part.sh p2 47332 view3d.spec view3d-modes view3d-navigation view3d-colour walk timeline tours & wait
else
bash $O/tools/part.sh p3 47331 pdf plot export opens panels storeys layers-groups layers-help engine smoke render-formats & bash $O/tools/part.sh p4 47332 colour-picker csp dialogs-batch-b dialogs-batch-c dialogs-contextmenus fonts menus-palettes onboarding pwa recent-files & wait
fi
rm -f "/media/dikay/Disco F/BidCad/.claude/worktrees/join/e2e/ab.config.ts"
