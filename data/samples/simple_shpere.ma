//Maya ASCII 2025 scene
requires maya "2025";
currentUnit -l centimeter -a degree -t film;

createNode transform -n "pSphere1";
createNode mesh -n "pSphereShape1" -p "pSphere1";
	setAttr -k off ".v";
	setAttr ".vir" yes;
	setAttr ".vif" yes;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr ".cuvs" -type "string" "map1";

createNode polySphere -n "polySphere1";
	setAttr ".r" 1;
	setAttr ".sa" 20;
	setAttr ".sh" 20;

connectAttr "polySphere1.out" "pSphereShape1.i";
connectAttr "pSphereShape1.iog" ":initialShadingGroup.dsm" -na;
