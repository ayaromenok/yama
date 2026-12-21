//Maya ASCII 2024 scene
//Name: sphere_example.ma
requires maya "2024";
currentUnit -l centimeter -a degree -f film;
createNode transform -n "nurbsSphere1";
	rename -uid "11111111-1111-1111-1111-111111111111";
	setAttr ".t" -type "double3" 0 0 0 ;
createNode nurbsSurface -n "nurbsSphereShape1" -p "nurbsSphere1";
	rename -uid "22222222-2222-2222-2222-222222222222";
	setAttr -k off ".v";
	setAttr ".vir" yes;
	setAttr ".vif" yes;
	setAttr ".tw" yes;
	setAttr ".covm[0]"  0 1 1;
	setAttr ".cdvm[0]"  0 1 1;
createNode makeNurbSphere -n "makeNurbSphere1";
	rename -uid "33333333-3333-3333-3333-333333333333";
	setAttr ".r" 1;
	setAttr ".s" 8;
	setAttr ".nsp" 1;
connectAttr "makeNurbSphere1.os" "nurbsSphereShape1.cr";
connectAttr "nurbsSphere1.iog.og[0]" "initialShadingGroup.dsm" -na;
// End of simple_sphere.ma
